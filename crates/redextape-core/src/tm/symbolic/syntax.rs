//! The symbolic machine's text form: the `.tm` file whose header says `encoding symbolic`.
//! `print_symbolic` writes it and `parse_symbolic_nav` reads it, and the two round-trip: the text of a
//! machine that `Machine::validate` passes, and that holds `rr`, with a type that a header can hold, parses to the
//! same machine and type.
//!
//! What follows is the whole format, for someone writing a reader with nothing else of this project. A reader
//! refuses a file whose text breaks any of it. `1 + 2` is this file:
//!
//! ```text
//! version 3
//! encoding symbolic
//! reg-tapes 3
//! arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
//! result Int
//! tapes rr r0 r1 pairs boxes work stack heap box
//! start pc0
//!
//! state pc0:
//!   -> r0 := 1, goto pc1
//! state pc1:
//!   -> r1 := 2, goto pc2
//! state pc2:
//!   -> rr := r0 +i r1, goto pc3
//!   -> goto overflow
//! state pc3:
//!   -> goto halt
//! state halt: accept
//! state overflow:
//! ```
//!
//! ## Lines and words
//!
//! - A line ends in LF, in CRLF or with the file. Whitespace is every character with Unicode's `White_Space`
//!   property. `;` starts a comment wherever it stands, and the comment runs to the end of its line. Blank lines
//!   and whitespace at either end of a line mean nothing.
//! - A line is words, separated by whitespace. `(`, `)` and `,` are each a word wherever they stand, so
//!   `n2i(r0)` is four words. Nothing else parts a word: `r0+1` is one word, and no expression.
//! - A type, or the declaration of one, is not split into words. Between the names and signs of a type, `->` being
//!   one sign, the only whitespace that may stand is spaces, tabs, form feeds and carriage returns. The same goes
//!   in a declaration from a field's `:` to the `,` or `}` after its type, and from a variant's `(` to its `)`.
//!   Any whitespace may stand between the declaration's other names and signs.
//! - Nor is a state's name, which is all that stands between `state` and the `:`, or after `start` or `goto`, but
//!   for the whitespace at its ends. It is one or more characters, none of them whitespace or one of
//!   `; * : [ ]`, so it can hold parentheses or a comma, or be spelled as a tape or a keyword is. What follows
//!   the `:` needs no whitespace before it.
//! - A number is decimal digits, from 0 to 2⁶⁴−1, or a `-` and then digits with no space between, from −2⁶³
//!   to −1. The digits may begin with zeros.
//!
//! ## The header
//!
//! The header is each of these lines once, in any order, with a line for each declared type, and nothing else. The
//! first `state` line ends it. The printer writes the lines in this order.
//!
//! | Line | Meaning |
//! |---|---|
//! | `version 3` | the version of this format |
//! | `encoding symbolic` | that the file holds a symbolic machine, not one whose cells hold characters |
//! | `reg-tapes N` | how many of the tapes hold registers, `shared` counted as one |
//! | `arithmetic ...` | that numbers follow the rules under "Values" |
//! | `result TYPE` | the type of the answer, which says how to read it |
//! | `tapes NAME...` | every tape, in any order |
//! | `start NAME` | the state a run begins in |
//!
//! What follows `version`, `encoding` or `arithmetic` is always the text in the file above, character for
//! character, but for whitespace at its ends.
//!
//! A type is `Nat`, `Int`, `Bool`, `Unit`, `Char`, `String`, `List<T>`, a tuple `(T, T, ...)`, a function
//! `(T, ...) -> T` or `() -> T`, or a declared type, `Name` or `Name<T, ...>`. Each type the file writes, on the
//! `result` line or in a declaration, nests at most 64 deep: a name alone is 0 deep, and a list, a tuple, a
//! function or a name with arguments is 1 deeper than the deepest type in it, a function's result included.
//!
//! Each declared type the result reaches, and no other, has one line among the header's,
//! `enum Name<T, ...> { Variant, Variant(T, ...) }` or `struct Name<T, ...> { field: T, ... }`. Without parameters
//! there is no `<...>`, and a variant without fields has no `(...)`. An `enum` has one variant or more; a `struct`
//! may have no field, as `struct Name {}`. A comma may follow the last variant or field. Each of these names is
//! ASCII letters, digits and `_`, does not begin with a digit and is not `_` alone, and only a variant's or a
//! field's may be that of a type that needs no declaration, such as `Nat`. No two parameters of a declaration share
//! a name, nor two variants, nor two fields. A parameter may have a declared type's name, its own declaration's
//! included, and inside the declaration that name, as the type of a field or in one, is the parameter, with no
//! `<...>` after it. A parameter stands for the argument given where the type is named, which gives one for each.
//!
//! ## Tapes
//!
//! A cell holds a blank, the mark `#`, or a number. A tape has no end on either side, its head starts on cell
//! 0, and every cell is blank but those listed here.
//!
//! | Tape | What it holds | At the start |
//! |---|---|---|
//! | `rr`, `r0`, `r1`, ..., `a0`, `a1`, ... | one register, in cell 0 | 0 in cell 0 |
//! | `shared(r4 r7 a0)` | one or more registers, one a cell from cell 0, in the order listed | 0 in each of those cells |
//! | `pairs` | how many pairs `heap` holds, in cell 0 | 0 in cell 0 |
//! | `boxes` | how many boxes `box` holds, in cell 0 | 0 in cell 0 |
//! | `work` | a number an instruction sets aside, in cell 0 | 0 in cell 0 |
//! | `stack` | the calls not yet returned from | all blank |
//! | `heap` | pairs of numbers, two cells each | all blank |
//! | `box` | `#` in cell 0, then a box a cell | `#` in cell 0 |
//!
//! No tape is listed twice and no register has two cells. A register's number is at most 2³²−1 and has no leading
//! zeros. Of the tapes, only `rr`, alone or in `shared`, must be there, and there are at most 64. A rule names the
//! shared tape `shared`, never by its registers, and may move only the heads of `shared`, `stack`, `heap` and
//! `box`.
//!
//! ## States and rules
//!
//! `state NAME:` begins a state, and the rule lines up to the next `state` line are its rules, in order. It may
//! have none. `state NAME: accept` is an accept state, which has none. There are at most 1,000,000 states, no two
//! share a name, and `start` and every `goto` name one of them.
//!
//! ```text
//! RULE    = [ "if" COND { "and" COND } ] "->" { ITEM "," } "goto" NAME
//! COND    = TAPE "==" "_" | TAPE "==" "#" | TAPE "is" "number" | EXPR
//! ITEM    = TAPE ":=" EXPR | TAPE ":=" "_" | "move" TAPE "L" | "move" TAPE "R"
//! EXPR    = OPERAND [ OP OPERAND ]
//! OPERAND = TAPE | NUMBER | "(" EXPR ")" | "n2i" "(" EXPR ")" | "i2n" "(" EXPR ")"
//! OP      = "+"  | "-"  | "*"  | "/"  | "%"  | "<"  | "<="  | ">"  | ">="  | "==" | "!="
//!         | "+i" | "-i" | "*i" | "/i" | "%i" | "<i" | "<=i" | ">i" | ">=i"
//! ```
//!
//! - The first three forms of `COND` test the cell under the tape's head: that it is blank, that it is the mark,
//!   that it is a number, 0 included. The fourth is the rule's guard, and a rule has at most one. The
//!   conditions come in any order; the printer writes the guard last.
//! - `TAPE := EXPR` writes a number under the tape's head and `TAPE := _` a blank. `move` takes the tape's
//!   head one cell left or right. The two kinds come in any order, and the printer writes the moves last. A
//!   rule writes no tape twice and moves none twice. A tape it does not write keeps its cell, and a head it
//!   does not move stays.
//! - No operator binds tighter than another, so an operand that is itself an operation is in parentheses:
//!   `(r0 + 1) * 2`. Parentheses nest at most 64 deep, those of `n2i` and `i2n` included. So do operations and
//!   conversions, counted together: `n2i(r0 + 1)` is 2 deep.
//!
//! ## Values
//!
//! A number is a 64-bit word, and the operator says how to read it: as a natural, 0 to 2⁶⁴−1, or as a signed
//! number in two's complement, −2⁶³ to 2⁶³−1. So a cell written `-3` and one written `18446744073709551613`
//! hold the same word, and nothing tells them apart. A tape's name stands for the number under its head.
//!
//! - `+`, `-`, `*`, `/` and `%` work on naturals: `+` and `*` give 2⁶⁴−1 where the result would be larger, `-`
//!   gives 0 where it would be negative, `/` rounds down and `%` is its remainder.
//! - `+i`, `-i`, `*i`, `/i` and `%i` work on signed numbers: `/i` rounds toward zero, and `%i` is its remainder,
//!   with the sign of the left operand.
//! - A comparison gives 1 when it holds and 0 when it does not. `<`, `<=`, `>` and `>=` compare naturals, the
//!   same with an `i` signed numbers, and `==` and `!=` words, for which the two readings agree.
//! - `n2i(E)` turns a natural into a signed number, and `i2n(E)` a signed number into a natural. The word stays
//!   the same.
//!
//! An expression has **no value** when any part of it
//!
//! - reads a tape whose cell is a blank or the mark,
//! - divides by 0, with `/`, `%`, `/i` or `%i`,
//! - is signed arithmetic whose result is outside −2⁶³ to 2⁶³−1, `%i` counted as out of range where `/i` is,
//!   which is −2⁶³ by −1, or
//! - converts a number the other reading has no room for: `n2i` of one over 2⁶³−1, `i2n` of a negative one.
//!
//! ## Running
//!
//! A step takes the first rule of the state that **fires**: every test holds, the guard, if there is one, has
//! a value and it is not 0, and every written expression has a value. All of that reads the cells as they
//! stood when the step began, so `rr := r0, r0 := rr` swaps. The step then writes, then moves, then goes to the
//! rule's state. A rule that does not fire, for want of a value too, is passed over for the next one.
//!
//! The run halts in an accept state, and in a state none of whose rules fires.
//!
//! - A run that halts in a state named `overflow` that is not an accept state has no answer: a signed result, or
//!   a natural turned into a signed number, left the signed range.
//! - After any other halt the answer is on the tapes.
//! - A fault, such as a division by 0 or the head of an empty list, does not halt: the machine goes to a
//!   state whose one rule leads back to itself. A reader needs a cap on steps to end such a run, and cannot
//!   tell it from any other that does not end.
//!
//! ## Reading the answer
//!
//! The answer is one word, in `rr`'s cell: cell 0 of the tape `rr`, or the cell of `shared` at `rr`'s place in its
//! list, the first being cell 0. Cells are counted from where the head started, wherever it ended. There is no
//! answer when that cell is a blank or the mark, or when its word does not fit the type, for example because a
//! `Bool` is neither 0 nor 1, a pair has a cell that is no number, a list never ends, a tuple or a `struct` has too
//! many or too few parts, or an `enum`'s number is no variant's.
//!
//! Some words point into `heap`. Pair `p`, counted from 1, is a head in cell 2(p−1) and a tail in cell
//! 2(p−1)+1.
//!
//! | Type | What the word `w` is |
//! |---|---|
//! | `Nat` | the natural `w` |
//! | `Int` | `w` read as a signed number |
//! | `Bool` | false when 0, true when 1 |
//! | `Unit` | the one value, whatever `w` is |
//! | `Char` | the code point `w`, which may be no character's |
//! | `List<T>` | the empty list when 0; else pair `w`, whose head is the first element, a `T`, and whose tail is the word of the rest, a `List<T>` |
//! | `String` | the word of the `List<Char>` of its characters |
//! | a tuple | laid out as a list of its parts, each part read at its own type |
//! | a `struct` | laid out as a tuple of its fields, in the order declared |
//! | an `enum` | laid out as a tuple of the variant's number, counted from 0 in the order declared, and then its fields |
//! | a function | a pair whose head stands for its code and whose tail is the word of a list of what it captured, with nothing in them to show |

mod parse;
mod print;

pub use parse::{SymbolicRuleFacts, parse_symbolic_nav, rule_at};
pub(in crate::tm) use parse::{ends_word, is_rule, rule_target};
pub use print::{RuleText, print_symbolic, print_symbolic_doc, print_symbolic_mapped, rule_text};

use crate::Diagnostic;
use crate::core::BinOp;
use crate::tm::build::OVERFLOW_STATE;
use crate::tm::comments::{AnchoredComment, TmAnchor};
use crate::tm::symbolic::machine::{Expr, Machine, Pat, Rule, State, TapeRole, Write};
use crate::tm::{Move, Reg, StateId};
use crate::ty::Ty;

/// The `version` of a symbolic machine's file. It has one of its own because `tapes` and the rules mean something
/// else than in a char machine's.
pub const SYMBOLIC_HEADER_VERSION: u32 = 3;

/// What the `arithmetic` line says, which is what `trace::eval_bin` does. A file that says anything else was
/// written for a simulator whose numbers behave differently.
pub const ARITHMETIC: &str = "nat 64-bit saturating, int 64-bit checked, division by 0 checked";

/// The header lines a file must have, in the order the printer writes them.
const REQUIRED: [&str; 7] = ["version", "encoding", "reg-tapes", "arithmetic", "result", "tapes", "start"];

/// Every operator the text form has, which leaves out `IEq` and `INe`: `Machine::validate` refuses both. Public
/// for the tests that build machines to print.
#[doc(hidden)]
pub const OPERATORS: [BinOp; 20] = [
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Div,
    BinOp::Mod,
    BinOp::Eq,
    BinOp::Ne,
    BinOp::Lt,
    BinOp::Le,
    BinOp::Gt,
    BinOp::Ge,
    BinOp::IAdd,
    BinOp::ISub,
    BinOp::IMul,
    BinOp::IDiv,
    BinOp::IMod,
    BinOp::ILt,
    BinOp::ILe,
    BinOp::IGt,
    BinOp::IGe,
];

/// Every tape but the register tapes, so every one whose word on the `tapes` line is always the same. Public as
/// `OPERATORS` is.
#[doc(hidden)]
pub const FIXED_TAPES: [TapeRole; 6] =
    [TapeRole::Pairs, TapeRole::Boxes, TapeRole::Work, TapeRole::Stack, TapeRole::Heap, TapeRole::Box];

/// An operator's spelling. `IEq` and `INe` are spelled as the operators that compute the same.
fn spelling(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Eq | BinOp::IEq => "==",
        BinOp::Ne | BinOp::INe => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::IAdd => "+i",
        BinOp::ISub => "-i",
        BinOp::IMul => "*i",
        BinOp::IDiv => "/i",
        BinOp::IMod => "%i",
        BinOp::ILt => "<i",
        BinOp::ILe => "<=i",
        BinOp::IGt => ">i",
        BinOp::IGe => ">=i",
    }
}

fn operator(word: &str) -> Option<BinOp> {
    OPERATORS.into_iter().find(|&op| spelling(op) == word)
}

/// A symbolic machine's file as authored: the machine, the type of its answer, and its comments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolicDocument {
    /// `None` exactly when `diagnostics` holds an error, and `result` with it.
    pub machine: Option<Machine>,
    pub result: Option<Ty>,
    /// Empty for a file with an error, which nothing will print.
    pub comments: Vec<AnchoredComment<TmAnchor>>,
    pub diagnostics: Vec<Diagnostic>,
}

/// A machine whose text has every form the format has: each operator and conversion, each test, a rule with
/// two tests and a guard, a nested expression, and a shared tape. The lowering emits no such machine, so a
/// check of another reader of the format has to ask for this one. It is valid, and computes nothing of use.
#[doc(hidden)]
#[must_use]
pub fn every_form() -> Machine {
    const RR: usize = 0;
    const R0: usize = 1;
    const SHARED: usize = 2;
    const STACK: usize = 6;
    const HEAP: usize = 7;
    const BOX: usize = 8;
    let at = Expr::At;
    let bin = |op, a, b| Expr::Bin(op, Box::new(a), Box::new(b));
    let to = |next: StateId| Rule { tests: Vec::new(), guard: None, writes: Vec::new(), moves: Vec::new(), next };
    let put = |t: usize, e: Expr| (t, Write::Value(e));

    let registers = [
        TapeRole::Reg(Reg::Rr),
        TapeRole::Reg(Reg::Loc(0)),
        TapeRole::Shared(vec![Reg::Loc(4), Reg::Loc(7), Reg::Arg(0)]),
    ];
    let tapes = registers.into_iter().chain(FIXED_TAPES).collect();
    let tested = Rule {
        tests: vec![(STACK, Pat::Number), (BOX, Pat::Mark)],
        guard: Some(bin(BinOp::Gt, bin(BinOp::Add, bin(BinOp::Sub, at(RR), at(R0)), Expr::Lit(1)), Expr::Lit(0))),
        writes: vec![put(R0, at(STACK)), (STACK, Write::Blank)],
        moves: vec![(STACK, Move::L), (HEAP, Move::R)],
        next: 0,
    };
    let blank = Rule {
        tests: vec![(STACK, Pat::Blank)],
        writes: vec![put(RR, Expr::Lit(u64::MAX)), put(SHARED, Expr::IntLit(-3))],
        moves: vec![(SHARED, Move::R)],
        ..to(1)
    };
    let converted = Rule {
        guard: Some(at(R0)),
        writes: vec![
            put(RR, bin(BinOp::ISub, Expr::NatToInt(Box::new(at(SHARED))), Expr::IntLit(i64::MIN))),
            put(R0, Expr::IntToNat(Box::new(bin(BinOp::IMul, at(R0), bin(BinOp::IAdd, at(RR), Expr::IntLit(-1)))))),
        ],
        ..to(1)
    };
    let each = |op| Rule { writes: vec![put(RR, bin(op, at(R0), at(SHARED)))], ..to(2) };
    let state = |name: &str, rules| State { name: name.to_string(), accept: false, rules };
    Machine {
        tapes,
        states: vec![
            state("pc0", vec![tested, blank, to(3)]),
            state("pc1.convert", vec![converted, to(2)]),
            state("ops", OPERATORS.into_iter().map(each).chain([to(4)]).collect()),
            state(OVERFLOW_STATE, Vec::new()),
            State { name: "halt".to_string(), accept: true, rules: Vec::new() },
        ],
        start: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::symbolic::machine::one_spelling;
    use crate::tm::syntax::MAX_REPORTED_DIAGNOSTICS;
    use crate::tm::test_fixtures::every_op;

    /// A tape of every role. A new role breaks the match, which is where it joins the list.
    fn every_role() -> Vec<TapeRole> {
        let roles = vec![
            TapeRole::Reg(Reg::Loc(0)),
            TapeRole::Shared(vec![Reg::Loc(1)]),
            TapeRole::Pairs,
            TapeRole::Boxes,
            TapeRole::Work,
            TapeRole::Stack,
            TapeRole::Heap,
            TapeRole::Box,
        ];
        for role in &roles {
            match role {
                TapeRole::Reg(_)
                | TapeRole::Shared(_)
                | TapeRole::Pairs
                | TapeRole::Boxes
                | TapeRole::Work
                | TapeRole::Stack
                | TapeRole::Heap
                | TapeRole::Box => {}
            }
        }
        roles
    }

    /// An operator that is not in `OPERATORS` would print and not parse.
    #[test]
    fn every_operator_reads_back() {
        for op in every_op() {
            assert_eq!(operator(spelling(op)), Some(one_spelling(op)), "{op:?} prints as `{}`", spelling(op));
        }
    }

    /// A tape that is not in `FIXED_TAPES` would print and not parse.
    #[test]
    fn every_tape_role_reads_back() {
        let tapes = [TapeRole::Reg(Reg::Rr)].into_iter().chain(every_role()).collect();
        let states = vec![State { name: "s".to_string(), accept: true, rules: Vec::new() }];
        let m = Machine { tapes, states, start: 0 };
        let (d, _) = parse_symbolic_nav(&print_symbolic(&m, &Ty::Nat));
        assert_eq!((d.machine, d.diagnostics), (Some(m), Vec::new()));
    }

    /// One cause can be an error on every rule, whether the line does not read, its `goto` names no state, or
    /// `Machine::problems` finds it. The cap bounds what is reported and nothing else: every name is still indexed,
    /// and a file at the cap reports every one.
    #[test]
    fn the_diagnostic_cap_bounds_the_report_and_not_the_index() {
        let states = vec![State { name: "s".to_string(), accept: true, rules: Vec::new() }];
        let tapes = [TapeRole::Reg(Reg::Rr)].into_iter().chain(every_role()).collect();
        let good = print_symbolic(&Machine { tapes, states, start: 0 }, &Ty::Nat);
        for (state, rule, message) in [
            ("state x:", "-> nope := 1, goto x", "unknown tape `nope`"),
            ("state x:", "-> goto nowhere", "unknown goto target `nowhere`"),
            ("state x:", "-> move rr R, goto x", "a `rr` tape's head stays on cell 0"),
        ] {
            let with = |rules: usize| format!("{good}{state}\n{}", format!("  {rule}\n").repeat(rules));

            let src = with(300);
            let (doc, nav) = parse_symbolic_nav(&src);
            assert!(doc.machine.is_none(), "{rule}");
            let (last, kept) = doc.diagnostics.split_last().unwrap();
            assert_eq!(kept.len(), MAX_REPORTED_DIAGNOSTICS, "{rule}");
            assert!(kept.iter().all(|d| d.message.contains(message)), "{rule}: {:?}", kept[0]);
            assert_eq!(
                (last.message.as_str(), last.span),
                ("200 further parse errors not reported", crate::Span::new(src.len(), src.len())),
                "{rule}"
            );
            let gotos = (0..).map_while(|i| nav.get(i)).filter(|o| o.def_kind().is_none()).count();
            assert_eq!(gotos, 301, "{rule}: `start` and 300 gotos");

            let at_cap = parse_symbolic_nav(&with(MAX_REPORTED_DIAGNOSTICS)).0.diagnostics;
            assert_eq!(at_cap.len(), MAX_REPORTED_DIAGNOSTICS, "{rule}");
            assert!(at_cap.iter().all(|d| d.message.contains(message)), "{rule}: with no summary");
        }
    }
}
