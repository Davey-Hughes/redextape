//! The symbolic machine's text form: what the printer writes for a real program, that every machine
//! the lowering builds comes back from its text, and that each mistake in a file is one diagnostic on
//! its own line. The module doc of `tm/symbolic/syntax.rs` is the format.

// Test target: a fixture that fails to build is the failure this file reports, so it panics on purpose.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

mod common;

use std::fs;
use std::path::Path;
use std::time::Instant;

use common::core_and_ty_in;
use redextape_core::Span;
use redextape_core::analysis::TokenClass;
use redextape_core::diagnostic::Severity;
use redextape_core::language::Language;
use redextape_core::tm::comments::{TmAnchor, TmDirective};
use redextape_core::tm::symbolic::{
    ARITHMETIC, Expr, MAX_EXPR_DEPTH, Machine, RegTapes, Rule, State, SymbolicDocument, TapeRole, Write, every_form,
    lower_for, parse_symbolic_nav, print_symbolic, print_symbolic_doc, print_symbolic_mapped,
};
use redextape_core::tm::{OptConfig, OptLevel, Reg, lower_program_with};
use redextape_core::ty::Ty;

/// The machine `src` lowers to at `level` with `ask`'s register tapes, and its result's type.
fn machine_of(language: Language, src: &str, level: OptLevel, ask: RegTapes) -> (Machine, Ty) {
    let (core, ty) = core_and_ty_in(language, src);
    let config = OptConfig::for_level(level);
    let prog = lower_program_with(&core, config).unwrap_or_else(|e| panic!("{src} does not lower: {e:?}"));
    let lowering = lower_for(&prog, config, ask).unwrap();
    let lowering = lowering.unwrap_or_else(|| panic!("{src} is too large at {level:?}"));
    (lowering.machine, ty)
}

fn parse(src: &str) -> SymbolicDocument {
    parse_symbolic_nav(src).0
}

/// The machine and type `src` holds, which must be a file with nothing wrong in it.
fn read(src: &str) -> (Machine, Ty) {
    let d = parse(src);
    assert_eq!(d.diagnostics, vec![], "in:\n{src}");
    (d.machine.unwrap(), d.result.unwrap())
}

#[test]
fn one_plus_two_prints_as_documented() {
    let (m, ty) = machine_of(Language::Redextape, "1 + 2", OptLevel::O0, RegTapes::Auto);
    let expected = "\
version 3
encoding symbolic
reg-tapes 3
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result Int
tapes rr r0 r1 pairs boxes work stack heap box
start pc0

state pc0:
  -> r0 := 1, goto pc1
state pc1:
  -> r1 := 2, goto pc2
state pc2:
  -> rr := r0 +i r1, goto pc3
  -> goto overflow
state pc3:
  -> goto halt
state halt: accept
state overflow:
";
    assert_eq!(print_symbolic(&m, &ty), expected);
}

/// The sources the sweep below runs besides the web examples.
const FIXTURES: [&str; 4] = [
    "1 + 2",
    "3 - 5",
    "fn add1(x) { x + 1 } [3, 1, 2, 5, 4].map(add1)",
    "fn fib(n) { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } } fib(10)",
];

/// Every web example and `FIXTURES` program, with the name its failures are reported under.
fn programs() -> Vec<(String, Language, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/examples");
    let mut out: Vec<(String, Language, String)> =
        FIXTURES.iter().map(|src| ((*src).to_string(), Language::Redextape, (*src).to_string())).collect();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let language = match path.extension().and_then(|e| e.to_str()) {
            Some("rxt") => Language::Redextape,
            Some("rxc") => Language::C,
            Some("rxml") => Language::Ml,
            other => panic!("{}: no language for {other:?}", path.display()),
        };
        out.push((
            path.file_name().unwrap().to_string_lossy().into_owned(),
            language,
            fs::read_to_string(&path).unwrap(),
        ));
    }
    out
}

#[test]
fn every_example_machine_round_trips() {
    let mut compared = 0;
    let mut wrong = Vec::new();
    for (name, language, src) in programs() {
        for level in [OptLevel::O0, OptLevel::O2] {
            for ask in [RegTapes::Auto, RegTapes::Count(1), RegTapes::Count(3)] {
                let (m, ty) = machine_of(language, &src, level, ask);
                assert_eq!(m.validate(), Vec::<String>::new(), "{name} {level:?} {ask:?}");
                let text = print_symbolic(&m, &ty);
                let d = parse(&text);
                if (d.machine.as_ref(), d.result.as_ref(), d.diagnostics.is_empty()) != (Some(&m), Some(&ty), true) {
                    wrong.push(format!("{name} {level:?} {ask:?}: {:?}", d.diagnostics));
                }
                compared += 1;
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(compared >= 200, "only {compared} machines were compared");
}

/// A valid file with a tape of every kind, which each refusal below breaks in one place.
const VALID: &str = "\
version 3
encoding symbolic
reg-tapes 3
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result Nat
tapes rr r0 shared(r1 a0) pairs boxes work stack heap box
start go

state go:
  if stack == _ -> r0 := 1, move stack R, goto go
  -> rr := r0 + 1, goto done
state done: accept
";

/// The span of `src`'s 1-based line `n`, its terminator left out, or the empty span at the start for line 0.
fn line_span(src: &str, n: usize) -> Span {
    if n == 0 {
        return Span::new(0, 0);
    }
    let start: usize = src.split_inclusive('\n').take(n - 1).map(str::len).sum();
    let len = src[start..].lines().next().unwrap().len();
    Span::new(start, start + len)
}

/// Why `src` is not refused with exactly `message` on line `n`, or `None` when it is.
fn not_refused(src: &str, n: usize, message: &str) -> Option<String> {
    let d = parse(src);
    let got: Vec<(Severity, Span, &str)> =
        d.diagnostics.iter().map(|d| (d.severity, d.span, d.message.as_str())).collect();
    let want = vec![(Severity::Error, line_span(src, n), message)];
    let empty = d.machine.is_none() && d.result.is_none() && d.comments.is_empty();
    (got != want || !empty).then(|| format!("want {want:?} and no machine, got {got:?}"))
}

/// `VALID` with each `(from, to)` replaced where `from` first stands.
fn edited(edits: Edits) -> String {
    edits.iter().fold(VALID.to_string(), |src, (from, to)| {
        assert!(src.contains(from), "the fixture has no {from:?}");
        src.replacen(from, to, 1)
    })
}

/// What `edited` replaces in `VALID`.
type Edits<'a> = &'a [(&'a str, &'a str)];

/// The edits to `VALID`, the line that is then wrong (0 for a line that is missing), and the message.
type Refusal<'a> = (Edits<'a>, usize, &'a str);

#[test]
fn each_refusal_names_its_line() {
    read(VALID);
    let too_deep = format!("r0 := {}r0{}", "(".repeat(65), ")".repeat(65));
    let operators_too_deep = format!("r0 := {}r0 + 1{}", "(".repeat(64), ") + 1".repeat(64));
    let too_deep = [("r0 := 1", too_deep.as_str())];
    let operators_too_deep = [("r0 := 1", operators_too_deep.as_str())];
    let arithmetic = format!("unsupported arithmetic (this build reads `{ARITHMETIC}`)");
    let vertical_tab = "`result` must name a type (Nat | Int | Bool | Unit | Char | String | List<T> | (T, ...) -> T | \
                        (T, T, ...) | Name<T, ...>) nested at most 64 deep, found `List<\u{b}Nat>`";
    // The file's `result` does not use `Shape`, so its declaration is the one thing wrong.
    let field = "expected `struct Name<T, ...> { field: T, ... }`, found `struct Shape";
    let (blank_in_a_field, digit_first, underscore) =
        (format!("{field} {{ a:\u{a0}Nat }}`"), format!("{field} {{ 1a: Nat }}`"), format!("{field} {{ _: Nat }}`"));
    // `Side<Nat>` is a type everywhere but in `Shape`, where `Side` is the parameter.
    let argument_to_a_parameter = format!("{field}<Side> {{ a: Side<Nat> }}`");
    let header: Vec<Refusal> = vec![
        (&[("version 3", "version 1")], 1, "a symbolic machine's file is `version 3`"),
        (&[("version 3", "version")], 1, "a symbolic machine's file is `version 3`"),
        (&[("version 3", "version 03")], 1, "a symbolic machine's file is `version 3`"),
        (&[("encoding symbolic", "encoding binary")], 2, "expected `encoding symbolic`, found `binary`"),
        (&[("version 3\n", "")], 0, "incomplete header: missing version"),
        (&[("start go\n", ""), ("reg-tapes 3\n", "")], 0, "incomplete header: missing reg-tapes, start"),
        (
            &[("reg-tapes 3", "reg-tapes 4")],
            3,
            "`reg-tapes 4` does not match the `tapes` line, which has 3 register tapes",
        ),
        (&[("reg-tapes 3", "reg-tapes +3")], 3, "expected `reg-tapes <count>`, found `+3`"),
        (&[("int 64-bit checked", "int 64-bit wrapping")], 4, &arithmetic),
        (&[("nat 64-bit", "nat  64-bit")], 4, &arithmetic),
        (&[("result Nat", "result Shape")], 5, "unknown type `Shape` in `result`"),
        (
            &[("result Nat", "result Nat\nenum Shape { Dot }")],
            6,
            "the type `Shape` is declared but `result` does not reach it",
        ),
        (&[("result Nat", "result List<\u{b}Nat>")], 5, vertical_tab),
        (&[("result Nat", "result Nat\nstruct Shape { a:\u{a0}Nat }")], 6, &blank_in_a_field),
        (&[("result Nat", "result Nat\nstruct Shape { 1a: Nat }")], 6, &digit_first),
        (&[("result Nat", "result Nat\nstruct Shape { _: Nat }")], 6, &underscore),
        (
            &[("result Nat", "result Side<Nat>\nstruct Shape<Side> { a: Side<Nat> }\nstruct Side<T> { a: T }")],
            6,
            &argument_to_a_parameter,
        ),
        (&[("result Nat", "result Nat\nenum Shape {}")], 6, "`Shape` declares no variants"),
        (
            &[("result Nat", "result Nat\nenum Shape { Dot() }")],
            6,
            "expected `enum Name<T, ...> { Variant, Variant(T, ...) }`, found `enum Shape { Dot() }`",
        ),
        (&[("tapes rr", "tapes a1"), ("rr := r0", "r0 := r0")], 6, "`rr` is on no tape"),
        (&[("work", "wrk")], 6, "unknown tape `wrk`"),
        (&[("r0 shared", "r00 shared")], 6, "unknown tape `r00`"),
        (&[("(r1 a0)", "(r1 a4294967296)")], 6, "`a4294967296` is not a register"),
        (&[("(r1 a0)", "(r1 b0)")], 6, "`b0` is not a register"),
        (&[("(r1 a0)", " r1 a0")], 6, "expected `(`"),
        (&[("start go", "start")], 7, "expected `start <name>`"),
        (&[("start go", "start stop")], 7, "unknown start state `stop`"),
        (&[("start go", "start go\nwidth 8")], 8, "`width` has no meaning for a symbolic machine"),
        (&[("start go", "start go\nslots 4")], 8, "`slots` has no meaning for a symbolic machine"),
        (&[("start go", "start go\ntape 0 #1#")], 8, "`tape` has no meaning for a symbolic machine"),
        (&[("start go", "start go\nreduced fold")], 8, "`reduced` has no meaning for a symbolic machine"),
        (&[("start go", "start go\nsteps 40")], 8, "`steps` has no meaning for a symbolic machine"),
        (&[("version 3", "version 3\nversion 3")], 2, "duplicate `version` directive"),
        (&[("result Nat", "result Nat\nresult Nat")], 6, "duplicate `result` directive"),
        (&[("start go", "start go\ntapes rr")], 8, "duplicate `tapes` line"),
        (&[("start go", "start go\nstart done")], 8, "duplicate `start` line"),
        (
            &[("start go\n", ""), ("done: accept\n", "done: accept\nstart go\n")],
            12,
            "`start` must precede the first `state` (header directives come before the states)",
        ),
    ];
    let states: Vec<Refusal> = vec![
        (&[("start go", "start go\n[_] -> write [_], move [S], goto go")], 8, "unrecognized line"),
        (&[("start go", "start go\n-> goto go")], 8, "rule outside any state"),
        (&[("goto done", "goto go"), ("state done:", "state done")], 12, "expected `state <name>:`"),
        (&[("state done: accept", "state done: accept\nstate : accept")], 13, "empty state name"),
        (&[("state done: accept", "state done: accept\nstate: accept")], 13, "empty state name"),
        (&[("state done: accept", "state done: accept\nstate:")], 13, "empty state name"),
        (&[("state done: accept", "state done: accept\nstate:accept")], 13, "empty state name"),
        (
            &[("state done: accept", "state done: accept\nstate:stop: accept")],
            13,
            "`state` needs a space after it, not a `:`",
        ),
        (&[("done: accept", "done: except")], 12, "expected `:` or `: accept` after the state name"),
        (&[("done: accept", "done: accept\nstate go: accept")], 13, "duplicate state name `go`"),
        (
            &[("done: accept", "done: accept\nstate a b: accept")],
            13,
            "state 2 name \"a b\" is not representable (whitespace or reserved char ; * : [ ])",
        ),
        (
            &[("done: accept", "done: accept\n  -> goto go")],
            13,
            "rule after accept state `done` (accept states have no rules)",
        ),
        (&[("goto done", "goto nowhere")], 11, "unknown goto target `nowhere`"),
    ];
    let rules: Vec<Refusal> = vec![
        (&[("r0 + 1", "r5 + 1")], 11, "unknown tape `r5`"),
        (&[("stack == _", "stk == _")], 10, "unknown tape `stk`"),
        (&[("stack == _", "stack != _")], 10, "expected a tape, a number or `(`, found `_`"),
        (&[("stack == _", "stack is blank")], 10, "expected `number`"),
        (&[("stack == _", "r0 and r1")], 10, "unknown tape `r1`"),
        (&[("stack == _", "r0 and rr")], 10, "a rule has at most one guard"),
        (&[("stack == _ ->", "stack == _")], 10, "expected `->`"),
        (&[("  -> rr", "  ->rr")], 11, "`->` needs a space after it"),
        (&[("  -> rr := r0 + 1, goto", "  ->goto")], 11, "`->` needs a space after it"),
        (&[("stack == _ -> r0", "stack == _ ->r0")], 10, "`->` needs a space after it"),
        (&[("r0 := 1", "r0 1")], 10, "expected `:=`"),
        (&[("r0 := 1,", "r0 := 1")], 10, "expected `,`"),
        (&[(", goto done", "")], 11, "expected `goto`"),
        (&[("goto done", "goto")], 11, "expected a goto target"),
        (&[("stack R", "stack S")], 10, "bad move (expected L/R)"),
        (&[("r0 + 1", "r0 + 1 + 1")], 11, "operators have no precedence: put one of the two operations in parentheses"),
        (&[("r0 + 1", "(r0 + 1")], 11, "expected `)`"),
        (&[("r0 + 1", "n2i r0")], 11, "expected `(`"),
        (&[("r0 + 1", "r0 ==i 1")], 11, "expected `,`"),
        (&[("r0 := 1", "r0 := +1")], 10, "expected a tape, a number or `(`, found `+1`"),
        (&[("r0 := 1", "r0 := 99999999999999999999")], 10, "`99999999999999999999` does not fit 64 bits"),
        (&[("r0 := 1", "r0 := -9223372036854775809")], 10, "`-9223372036854775809` does not fit 64 bits"),
        (&too_deep, 10, "an expression nests deeper than 64"),
    ];
    // What only `validate` finds, once the file parses.
    let machine: Vec<Refusal> = vec![
        (&[("work", "pairs")], 6, "two tapes are named `pairs`"),
        (&[("(r1 a0)", "(r1 r0)")], 6, "register `r0` has two cells"),
        (&[("(r1 a0)", "()")], 6, "the `shared` tape holds no register"),
        (&[("r0 := 1", "r0 := -0")], 10, "the literal 0 is signed but not negative"),
        (&[("r0 := 1", "r0 := 1, r0 := 2")], 10, "writes tape 1 (`r0`) twice"),
        (&[("move stack R", "move stack R, move stack L")], 10, "moves tape 6 (`stack`) twice"),
        (&[("move stack R", "move r0 R")], 10, "moves tape 1 (`r0`) R, but a `r0` tape's head stays on cell 0"),
        (&operators_too_deep, 10, "an expression nests deeper than 64"),
    ];
    let wrong: Vec<String> = [header, states, rules, machine]
        .iter()
        .flatten()
        .filter_map(|(edits, n, message)| {
            not_refused(&edited(edits), *n, message).map(|why| format!("{edits:?}: {why}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Text built to exhaust a reader gets the one diagnostic any other mistake gets.
#[test]
fn hostile_text_is_refused() {
    let guard = |open: &str| edited(&[("stack == _", &format!("{} r0", open.repeat(100_000)))]);
    let tapes: Vec<String> = (0..58).map(|k| format!("r{k}")).collect();
    let tapes = format!("tapes rr {} pairs boxes work stack heap box", tapes.join(" "));
    let cases = [
        (guard("("), 10, "an expression nests deeper than 64"),
        (guard("n2i("), 10, "an expression nests deeper than 64"),
        (edited(&[("r0 := 1", "r0 := 18446744073709551616")]), 10, "`18446744073709551616` does not fit 64 bits"),
        (
            edited(&[
                ("tapes rr r0 shared(r1 a0) pairs boxes work stack heap box", &tapes),
                ("reg-tapes 3", "reg-tapes 59"),
            ]),
            6,
            "65 tapes, more than MAX_TAPES (64)",
        ),
    ];
    for (src, line, message) in &cases {
        assert_eq!(not_refused(src, *line, message), None);
    }
}

/// The blanks at the end of a line are read once and not once for each word, which on this line would take
/// thousands of times as long. An editor parses the file on every change, so it would hang. The bound is the time
/// of the same line with its blanks in front, so that a slow or busy machine is slow at both.
#[test]
fn blanks_after_a_long_rule_cost_what_blanks_before_it_do() {
    let blanks = " ".repeat(100_000);
    let rule = format!("if {} -> goto go", vec!["stack == _"; 5_000].join(" and "));
    let timed = |line: String| {
        let src = edited(&[("  if stack == _ -> r0 := 1, move stack R, goto go", &line)]);
        let start = Instant::now();
        let read = read(&src);
        (read, start.elapsed())
    };
    let (want, before) = timed(format!("{blanks}{rule}"));
    let (got, after) = timed(format!("{rule}{blanks}"));
    assert!(got == want, "the two files hold different machines");
    assert!(after < before * 200, "{after:?} with the blanks after the rule, {before:?} with them before it");
}

/// The deepest expression `validate` takes is one the parser reads back, in each form that nests, so the
/// two limits are one. The last form nests a conversion and an operation by turns, which count together.
#[test]
fn the_deepest_expression_round_trips() {
    let at = |t| Expr::At(t);
    let forms: [fn(Expr, usize) -> Expr; 4] = [
        |e, _| Expr::Bin(redextape_core::core::BinOp::Add, Box::new(e), Box::new(Expr::Lit(1))),
        |e, _| Expr::Bin(redextape_core::core::BinOp::ISub, Box::new(Expr::IntLit(-1)), Box::new(e)),
        |e, _| Expr::NatToInt(Box::new(e)),
        |e, level| {
            if level % 2 == 0 {
                Expr::NatToInt(Box::new(e))
            } else {
                Expr::Bin(redextape_core::core::BinOp::Add, Box::new(e), Box::new(Expr::Lit(1)))
            }
        },
    ];
    for wrap in forms {
        let machine = |depth: usize| {
            let e = (0..depth).fold(at(0), wrap);
            let rule = Rule { tests: vec![], guard: None, writes: vec![(0, Write::Value(e))], moves: vec![], next: 0 };
            let states = vec![State { name: "s".to_string(), accept: false, rules: vec![rule] }];
            Machine { tapes: vec![TapeRole::Reg(Reg::Rr)], states, start: 0 }
        };
        let deepest = machine(MAX_EXPR_DEPTH);
        assert_eq!(deepest.validate(), Vec::<String>::new());
        assert_eq!(read(&print_symbolic(&deepest, &Ty::Nat)), (deepest, Ty::Nat));
        let past = machine(MAX_EXPR_DEPTH + 1);
        assert_eq!(past.validate(), ["state 0 `s` rule 0: an expression nests deeper than 64"]);
        assert_eq!(not_refused(&print_symbolic(&past, &Ty::Nat), 10, "an expression nests deeper than 64"), None);
    }
}

#[test]
fn header_lines_take_any_order() {
    let ty = "result Shape\nenum Shape { Dot, Box(Side) }\nstruct Side { len: Nat }";
    let canonical = edited(&[("result Nat", ty)]);
    let want = read(&canonical);
    let (header, states) = canonical.split_once("\n\n").unwrap();
    let mut lines: Vec<&str> = header.lines().collect();
    for _ in 0..lines.len() {
        lines.rotate_left(1);
        for order in [lines.clone(), lines.iter().rev().copied().collect()] {
            assert_eq!(read(&format!("{}\n\n{states}", order.join("\n"))), want);
        }
    }
}

#[test]
fn moves_and_writes_take_any_order() {
    let rule = "if stack is number and box == # and r0 > 1 -> rr := r0, r0 := 0, move stack L, move heap R, goto go";
    let file = |rule: &str| edited(&[("if stack == _ -> r0 := 1, move stack R, goto go", rule)]);
    let want = read(&file(rule));
    for other in [
        "if stack is number and box == # and r0 > 1 -> move stack L, move heap R, rr := r0, r0 := 0, goto go",
        "if stack is number and box == # and r0 > 1 -> rr := r0, move stack L, r0 := 0, move heap R, goto go",
        "if r0 > 1 and stack is number and box == # -> rr := r0, r0 := 0, move stack L, move heap R, goto go",
        "if stack is number and (r0 > 1) and box == # -> rr := (r0),r0 := ((0)) , move stack L ,move heap R,goto go",
    ] {
        assert_eq!(read(&file(other)), want, "{other}");
    }
}

/// What the format leaves to the writer reads as what the printer writes.
#[test]
fn loose_spellings_read_as_the_printed_ones() {
    let same: [(Edits, Edits); 11] = [
        (&[], &[("done: accept", "done:accept")]),
        (&[], &[("done: accept", "done : accept")]),
        (
            &[("goto done", "goto (x"), ("state done", "state (x")],
            &[("goto done", "goto(x"), ("state done", "state(x")],
        ),
        (&[], &[("r0 := 1", "r0 := 001")]),
        (&[("r0 := 1", "r0 := -7")], &[("r0 := 1", "r0 := -007")]),
        (&[], &[("reg-tapes 3", "reg-tapes 03")]),
        (&[], &[("r0 + 1", "r0\u{a0}+\u{3000}1")]),
        (&[("(r1 a0)", "(r1 a4294967295)")], &[("(r1 a0)", "( r1 a4294967295 )")]),
        (&[("result Nat", "result () -> List<Nat>")], &[("result Nat", "result ( )->List < Nat >")]),
        (
            &[("result Nat", "result Shape<Nat>\nenum Shape<T> { Nat, Box(T, Nat) }")],
            &[(
                "result Nat",
                "result Shape<\u{c}Nat>\u{a0}\n\
                 enum\u{b}Shape\u{a0}<\u{a0}T\u{3000}>{\u{a0}Nat\u{b},Box\u{a0}(\tT ,\rNat)\u{a0},\u{a0}}\u{a0}",
            )],
        ),
        (
            &[("result Nat", "result Shape\nstruct Shape { a: Side }\nstruct Side {}")],
            &[("result Nat", "result Shape\nstruct Shape{\u{a0}a\u{a0}:Side,\u{a0}}\nstruct Side {\u{a0}}")],
        ),
    ];
    for (printed, loose) in same {
        assert_eq!(read(&edited(loose)), read(&edited(printed)), "{loose:?}");
    }
    assert_eq!(read(&VALID.replace('\n', "\r\n")), read(VALID));
    assert_eq!(read(VALID.trim_end()), read(VALID));
}

/// A parameter may have a declared type's name, and inside the declaration that name is the parameter. A program can
/// declare its types so, and its file has to read back as the same types.
#[test]
fn a_parameter_hides_the_declared_type_of_its_name() {
    for (src, declaration) in [
        ("enum B { Y, Z } enum A<B> { X(B) } (A::X(5), B::Z)", "\nenum A<B> { X(B) }\nenum B { Y, Z }\n"),
        ("enum A<A> { X(A) } A::X(5)", "\nenum A<A> { X(A) }\n"),
    ] {
        let (m, ty) = machine_of(Language::Redextape, src, OptLevel::O2, RegTapes::Auto);
        let text = print_symbolic(&m, &ty);
        assert!(text.contains(declaration), "{text}");
        assert_eq!(read(&text), (m, ty), "{src}");
    }
}

/// Each type a file writes nests at most 64 deep by itself, in each form that nests, so a name adds nothing for
/// what its declaration holds.
#[test]
fn each_type_written_nests_64_deep() {
    let nested = |deep: usize, (open, close): (&str, &str)| format!("{}Nat{}", open.repeat(deep), close.repeat(deep));
    let reads = |result: &str, field: &str| {
        let types = format!("result {result}\nstruct Shape<T> {{ a: T, b: {field} }}");
        parse(&edited(&[("result Nat", &types)])).machine.is_some()
    };
    let shape = ("Shape<", ">");
    for form in [("List<", ">"), ("(Nat, ", ")"), ("(", ") -> Nat"), ("() -> ", ""), shape] {
        let on_the_line = |deep: usize| reads(&format!("(Shape<Nat>, {})", nested(deep - 1, form)), "Nat");
        let in_a_field = |deep: usize| reads(&nested(64, shape), &nested(deep, form));
        assert!(on_the_line(64) && !on_the_line(65), "{form:?} on the `result` line");
        assert!(in_a_field(64) && !in_a_field(65), "{form:?} in a field");
    }
}

/// `every_form` holds every form the format has, is a valid machine and comes back from its text.
#[test]
fn every_form_round_trips() {
    let m = every_form();
    assert_eq!(m.validate(), Vec::<String>::new());
    let text = print_symbolic(&m, &Ty::Int);
    assert_eq!(read(&text), (m, Ty::Int));
    let padded = text.replace('\n', " \n");
    let operators = "+ - * / % == != < <= > >= +i -i *i /i %i <i <=i >i >=i";
    let forms = operators.split(' ').map(|op| format!(" {op} ")).chain(
        [
            "n2i(",
            "i2n(",
            "== _ ",
            "== # ",
            " is number ",
            " shared(",
            " := _",
            " := -",
            " ((",
            " L,",
            " R,",
            ": accept ",
        ]
        .map(str::to_string),
    );
    let missing: Vec<String> = forms.filter(|form| !padded.contains(form.as_str())).collect();
    assert!(missing.is_empty(), "missing {missing:?} from:\n{text}");
    let two_tests_and_a_guard = |r: &Rule| r.tests.len() == 2 && r.guard.is_some();
    assert!(every_form().states.iter().flat_map(|s| &s.rules).any(two_tests_and_a_guard));
}

#[test]
fn every_non_blank_byte_has_a_class() {
    let (text, spans) = print_symbolic_mapped(&every_form(), &Ty::List(Box::new(Ty::Int)));
    assert_eq!(text, print_symbolic(&every_form(), &Ty::List(Box::new(Ty::Int))));
    let mut end = 0;
    for (span, class) in &spans {
        assert!(end <= span.start && span.start < span.end, "{span:?} ({class:?}) begins before {end}");
        assert_eq!(text[end..span.start].trim(), "", "no class, before {span:?}");
        end = span.end;
    }
    assert_eq!(text[end..].trim(), "", "no class, after the last span");
}

/// The classes of one file's tokens in order, so a name's class is pinned by where it stands: `r0` is a
/// `Register`, and a state is a `Label` where it is defined and a `StateName` where it is named.
#[test]
fn a_file_is_classified_token_by_token() {
    use TokenClass::{Ident as Id, Keyword as Kw, Label as Lb, Move as Mv, Nat as Nt, Operator as Op, Punct as Pu};
    use TokenClass::{Register as Rg, StateName as Sn, TapeSymbol as Ts};
    let src = "\
version 3
encoding symbolic
reg-tapes 2
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result List<Int>
tapes rr shared(r0 a0) stack box
start go

state go:
  if stack == _ and box == # and stack is number and rr == 0 -> rr := n2i(shared) -i (rr +i -3), stack := _, move stack L, goto go
state halt: accept
";
    let (m, ty) = read(src);
    let (text, spans) = print_symbolic_mapped(&m, &ty);
    assert_eq!(text, src);
    let got: Vec<(&str, TokenClass)> = spans.iter().map(|(s, c)| (&text[s.start..s.end], *c)).collect();
    let header = [
        vec![("version", Kw), ("3", Nt), ("encoding", Kw), ("symbolic", Id), ("reg-tapes", Kw), ("2", Nt)],
        vec![("arithmetic", Kw), (ARITHMETIC, Id)],
        vec![("result", Kw), ("List", Id), ("<", Pu), ("Int", Id), (">", Pu)],
        vec![("tapes", Kw), ("rr", Rg), ("shared", Rg), ("(", Pu), ("r0", Rg), ("a0", Rg), (")", Pu)],
        vec![("stack", Rg), ("box", Rg), ("start", Kw), ("go", Sn)],
    ];
    let states = [
        vec![("state", Kw), ("go", Lb), (":", Pu)],
        vec![("if", Kw), ("stack", Rg), ("==", Op), ("_", Ts), ("and", Kw), ("box", Rg), ("==", Op), ("#", Ts)],
        vec![("and", Kw), ("stack", Rg), ("is", Kw), ("number", Kw)],
        vec![("and", Kw), ("rr", Rg), ("==", Op), ("0", Nt), ("->", Pu)],
        vec![("rr", Rg), (":=", Op), ("n2i", Kw), ("(", Pu), ("shared", Rg), (")", Pu), ("-i", Op)],
        vec![("(", Pu), ("rr", Rg), ("+i", Op), ("-3", Nt), (")", Pu), (",", Pu)],
        vec![("stack", Rg), (":=", Op), ("_", Ts), (",", Pu)],
        vec![("move", Kw), ("stack", Rg), ("L", Mv), (",", Pu), ("goto", Kw), ("go", Sn)],
        vec![("state", Kw), ("halt", Lb), (":", Pu), ("accept", Kw)],
    ];
    assert_eq!(got, header.into_iter().chain(states).flatten().collect::<Vec<_>>());
}

/// A comment above and after every kind of line keeps its place through a parse and a print, and a
/// declaration's comments follow it into name order.
#[test]
fn comments_keep_their_lines() {
    let canonical = "\
version 3
encoding symbolic
reg-tapes 1
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result Shape
enum Shape { Dot, Box(Side) }
struct Side { len: Nat }
tapes rr stack
start go
state go:
  if stack == _ -> goto done
  -> goto go
state done: accept
";
    let commented: String = canonical
        .lines()
        .enumerate()
        .map(|(n, line)| {
            let indent = if line.starts_with("  ") { "  " } else { "" };
            let gap = if line == "state go:" { "\n" } else { "" };
            format!("{gap}{indent}; above {n}\n{line}  ; after {n}\n")
        })
        .chain(["; the end\n".to_string()])
        .collect();
    let d = parse(&commented);
    assert_eq!(d.diagnostics, vec![]);
    assert_eq!(print_symbolic_doc(&d).as_deref(), Some(commented.as_str()));
    let anchors: Vec<TmAnchor> = d.comments.iter().step_by(2).map(|c| c.anchor).collect();
    let directives = [
        TmDirective::Version,
        TmDirective::Encoding,
        TmDirective::RegTapes,
        TmDirective::Arithmetic,
        TmDirective::Result,
        TmDirective::Decl(0),
        TmDirective::Decl(1),
    ];
    let states = [
        TmAnchor::Tapes,
        TmAnchor::Start,
        TmAnchor::State(0),
        TmAnchor::Rule { state: 0, index: 0 },
        TmAnchor::Rule { state: 0, index: 1 },
        TmAnchor::State(1),
        TmAnchor::Eof,
    ];
    assert_eq!(anchors, directives.map(TmAnchor::Directive).into_iter().chain(states).collect::<Vec<_>>());

    let (shape, side) = ("enum Shape { Dot, Box(Side) }  ; after 5\n", "struct Side { len: Nat }  ; after 6\n");
    let swapped = commented.replace(shape, "@").replace(side, shape).replace('@', side);
    let swapped = swapped.replace("above 5", "@").replace("above 6", "above 5").replace('@', "above 6");
    assert_ne!(swapped, commented);
    assert_eq!(print_symbolic_doc(&parse(&swapped)).as_deref(), Some(commented.as_str()));
    assert_eq!(print_symbolic_doc(&parse(&commented.replace('\n', "\r\n"))).as_deref(), Some(commented.as_str()));
}

/// A document prints nothing exactly when it holds an error.
#[test]
fn a_file_with_an_error_does_not_print() {
    assert_eq!(print_symbolic_doc(&parse(VALID)).as_deref(), Some(VALID));
    assert_eq!(print_symbolic_doc(&parse(&edited(&[("goto done", "goto nowhere")]))), None);
}

/// Every state name in a file is indexed at its own span, however it is spaced, and a `goto` finds its
/// state even on a line that is wrong.
#[test]
fn state_names_are_indexed_in_a_file_with_an_error() {
    let src = edited(&[
        ("start go", "start   go ; first"),
        ("  -> rr := r0 + 1, goto done", "\t->  rr := r0 + 1 ,goto   done  ; last"),
        ("r0 := 1", "r0 := oops"),
    ]);
    let (d, nav) = parse_symbolic_nav(&src);
    assert_eq!(d.diagnostics.len(), 1, "{:?}", d.diagnostics);
    let names = |from: &str, name: &str| src.find(from).unwrap() + from.rfind(name).unwrap();
    for (reference, definition, name) in
        [("start   go", "state go", "go"), ("R, goto go", "state go", "go"), (",goto   done", "state done", "done")]
    {
        let (i, found) = nav.at(names(reference, name)).unwrap();
        assert_eq!(&src[found.span.start..found.span.end], name);
        let target = nav.get(nav.definition_of(i).unwrap()).unwrap();
        assert_eq!(target.span.start, names(definition, name));
        assert_eq!(&src[target.span.start..target.span.end], name);
    }
}

/// Whatever is wrong with a rule, the `goto` at its end finds its state.
#[test]
fn a_goto_finds_its_state_past_any_mistake() {
    const RULE: &str = "-> rr := r0 + 1, goto done";
    /// Whether `name` in the last `goto NAME` is indexed at its own span and leads to its state.
    fn leads(src: &str, name: &str) -> bool {
        let (_, nav) = parse_symbolic_nav(src);
        let at = src.rfind(&format!("goto {name}")).unwrap() + "goto ".len();
        let definition = src.find(&format!("state {name}")).unwrap() + "state ".len();
        let target = nav.at(at).filter(|(_, found)| found.span == Span::new(at, at + name.len()));
        let target = target.and_then(|(i, _)| nav.get(nav.definition_of(i)?));
        target.is_some_and(|target| target.span == Span::new(definition, definition + name.len()))
    }
    assert!(leads(VALID, "done"));
    let broken = [
        "-> rr := , goto done",
        "-> rr := oops, goto done",
        "-> rr := goto, goto done",
        "-> rr := (r0 + 1, goto done",
        "-> rr := r0 + 1 goto done",
        "-> move rr,goto done",
        "if -> goto done",
        "if r0 goto done",
        "rr := r0 + 1, goto done",
        "[_] -> write [_], move [S], goto done",
        "goto done",
    ];
    for line in broken {
        let src = edited(&[(RULE, line)]);
        assert_eq!(parse(&src).diagnostics.len(), 1, "{line}");
        assert!(leads(&src, "done"), "{line}");
    }
    let after_accept = edited(&[("state done: accept", "state done: accept\n  -> goto go")]);
    assert!(leads(&after_accept, "go"));
}
