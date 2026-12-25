//! The symbolic Turing machine, a third machine beside unary and binary whose cells hold whole
//! numbers, so that `add rr, r0, r1` is the one rule `rr := r0 + r1`. See
//! `docs/superpowers/specs/2026-12-18-symbolic-tm-design.md`.
//!
//! It is still a Turing machine. It has a fixed list of tapes and finitely many states, a step reads
//! only the cells under the heads, and each head moves at most one cell a step; a tape that holds one
//! value never moves its head at all. A cell holds the blank, the mark, a `u64` or an `i64`, so the
//! alphabet is finite, if large, and a rule's guard and expressions write in one line the finite set of
//! plain transitions they stand for. `Machine::validate` checks the parts of this a machine can break.
//!
//! Its text form is documented at the head of `tm/symbolic/syntax.rs`.

mod cursor;
mod lower;
mod machine;
mod sim;
mod syntax;

pub use cursor::SymbolicCursor;
pub use lower::{Lowering, MAX_REG_TAPES, RegTapes, RegTapesError, lower, lower_for, lower_with, resolve_reg_tapes};
pub use machine::{Cell, Expr, MAX_EXPR_DEPTH, Machine, Pat, Rule, State, TapeRole, Write};
pub use sim::{Final, Tape, initial_tapes, simulate};
pub use syntax::{
    ARITHMETIC, FIXED_TAPES, OPERATORS, RuleText, SYMBOLIC_HEADER_VERSION, SymbolicDocument, SymbolicRuleFacts,
    every_form, parse_symbolic_nav, print_symbolic, print_symbolic_doc, print_symbolic_mapped, rule_at, rule_text,
};
pub(in crate::tm) use syntax::{ends_word, is_rule, rule_target};

use crate::core::Core;
use crate::tm::decode::{joined, reached_cells};
use crate::tm::rxm::decode_rxm_ty_untagged_reason;
use crate::tm::{
    DecodeFailure, LowerError, OptConfig, Program, Reg, RunFailure, RxmForm, RxmOutcome, TmCaps, TmStatus,
    lower_program_as,
};
use crate::ty::Ty;
use crate::value::Value;

/// What a halt in `overflow` means. A cell holds every number the language has, so only a signed result, or a `Nat`
/// turned into an `Int`, leaves a range there.
pub const SIGNED_OVERFLOW: &str = "a signed number left the 64-bit range";

/// How a run of the symbolic machine ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolicRun {
    /// Halted, in `halt` or in a state none of whose rules matched, after `steps` steps.
    Ran { outcome: RxmOutcome, steps: u64 },
    /// Met the step or cell cap. A fault spins until the step cap, so it ends here, as on the char
    /// machines.
    HitCap,
    /// Halted in `overflow`: a signed result, or a `Nat` turned into an `Int`, that no `i64` holds. The
    /// char machines end such a run in their overflow guard too.
    Overflow,
    /// `lower_for` gave no machine for the program: its machine would pass `MAX_MACHINE_STATES`, or the lowering
    /// found no tape for a register the program names.
    TooLarge,
    /// The program has no rxm lowering.
    LowerError(LowerError),
}

/// A run's final tapes as rxm's outcome, for rxm's decoders: `rr`'s cell and HEAP's pairs. A signed number goes
/// in as its word, which those decoders read as two's complement. A machine without a number in `rr`'s cell
/// reads 0 there, as rxm reads a register never written; `value_of_run`, which reads files, refuses it.
#[must_use]
pub fn outcome(m: &Machine, tapes: &[Tape]) -> RxmOutcome {
    RxmOutcome { result: result_word(m, tapes).unwrap_or(0), heap: heap_pairs(m, tapes) }
}

/// The word in `rr`'s cell, if a tape has that cell and it holds a number. A cell counts from where the head
/// began, so `rr`'s is found wherever the head ended.
fn result_word(m: &Machine, tapes: &[Tape]) -> Option<u64> {
    let (tape, cell) = m.reg_cell(Reg::Rr)?;
    tapes.get(tape)?.cell(cell).word()
}

/// What `heap_pairs` puts where HEAP has a cell that is no number. A decoder that comes to a pair in a file's
/// answer follows its tail, and this tail leads past the end of any heap, which no type admits. So the pair
/// spoils an answer that reaches it and no other.
const BROKEN_PAIR: (u64, u64) = (u64::MAX, u64::MAX);

/// HEAP's pairs, cells `(2j, 2j + 1)` from cell 0 up to the last pair of two numbers. A pair is named by its
/// place, so one that is not two numbers is kept, as `BROKEN_PAIR`. Only a file someone wrote or changed by
/// hand has one: a lowered machine fills HEAP in order.
fn heap_pairs(m: &Machine, tapes: &[Tape]) -> Vec<(u64, u64)> {
    let (mut pairs, mut whole) = (Vec::new(), 0);
    for cells in heap(m, tapes).map_or(&[][..], Tape::cells_from_zero).chunks(2) {
        if let [head, tail] = cells
            && let Some(pair) = head.word().zip(tail.word())
        {
            pairs.push(pair);
            whole = pairs.len();
        } else {
            pairs.push(BROKEN_PAIR);
        }
    }
    pairs.truncate(whole);
    pairs
}

fn heap<'t>(m: &Machine, tapes: &'t [Tape]) -> Option<&'t Tape> {
    m.tapes.iter().position(|role| *role == TapeRole::Heap).and_then(|t| tapes.get(t))
}

/// The HEAP cells the answer `tapes` hold reaches when read as a `ty`, as `from..to` runs that ascend and never
/// touch, counted as `Tape::window` counts. `tm::result_heap_runs` gives a char machine's. Empty for an answer that
/// no pair holds, such as a number or an empty list, and for a machine with no number in `rr`'s cell.
#[must_use]
pub fn result_heap_runs(m: &Machine, tapes: &[Tape], ty: &Ty) -> Vec<(usize, usize)> {
    let (Some(word), Some(heap)) = (result_word(m, tapes), heap(m, tapes)) else {
        return Vec::new();
    };
    let (reached, _) = reached_cells(word, ty, &heap_pairs(m, tapes));
    let zero = heap.cells() - heap.cells_from_zero().len();
    joined(reached.into_iter().map(|i| (zero + 2 * i, zero + 2 * i + 2)))
}

/// The value a finished run of `m` leaves as a `result`, by the rules under "Running" and "Reading the answer"
/// in `tm/symbolic/syntax.rs`: a capped run first, then one that halted in `overflow`, then what the tapes hold.
///
/// # Errors
///
/// [`RunFailure`]: `HitCap`, `Overflow`, and `Decode` when `rr`'s cell holds no number, when its word does not fit
/// `result`, or when the decode runs out of budget. Never `NotAccept`: no symbolic machine is a reduction.
pub fn value_of_run(m: &Machine, result: &Ty, end: &Final) -> Result<Value, RunFailure> {
    match end.status {
        TmStatus::HitCap => return Err(RunFailure::HitCap),
        TmStatus::Halted if m.is_overflow(end.state) => return Err(RunFailure::Overflow),
        TmStatus::Halted => {}
    }
    let Some(word) = result_word(m, &end.tapes) else {
        return Err(RunFailure::Decode(DecodeFailure::Mismatch));
    };
    let outcome = RxmOutcome { result: word, heap: heap_pairs(m, &end.tapes) };
    decode_rxm_ty_untagged_reason(&outcome, result).map_err(RunFailure::Decode)
}

/// Lowers `prog` with the register tapes `reg_tapes` resolves to and full-bank `Call` frames, and runs it
/// under `caps`.
///
/// # Errors
///
/// `resolve_reg_tapes`'s, for a count it refuses.
pub fn run_symbolic_program(prog: &Program, reg_tapes: RegTapes, caps: TmCaps) -> Result<SymbolicRun, RegTapesError> {
    run_symbolic_program_with(prog, OptConfig::default(), reg_tapes, caps)
}

/// `run_symbolic_program` over a program `lower_program_with` lowered under `config`, laid out with the
/// `Call` frames `OptConfig::frame_mode` picks.
///
/// # Errors
///
/// As `run_symbolic_program`.
pub fn run_symbolic_program_with(
    prog: &Program,
    config: OptConfig,
    reg_tapes: RegTapes,
    caps: TmCaps,
) -> Result<SymbolicRun, RegTapesError> {
    let Some(lowering) = lower_for(prog, config, reg_tapes)? else {
        return Ok(SymbolicRun::TooLarge);
    };
    let end = simulate(&lowering.machine, caps, &mut |_| {});
    Ok(match end.status {
        TmStatus::Halted if lowering.machine.is_overflow(end.state) => SymbolicRun::Overflow,
        TmStatus::Halted => SymbolicRun::Ran { outcome: outcome(&lowering.machine, &end.tapes), steps: end.steps },
        TmStatus::HitCap => SymbolicRun::HitCap,
    })
}

/// Lowers `core` to rxm in `form` and runs it with the `Call` frames that form's machines take, as
/// `run_symbolic_program_with` does.
///
/// # Errors
///
/// `resolve_reg_tapes`'s, for a count it refuses, whether or not `core` lowers to rxm.
pub fn run_symbolic(
    core: &Core,
    form: RxmForm,
    reg_tapes: RegTapes,
    caps: TmCaps,
) -> Result<SymbolicRun, RegTapesError> {
    lower::in_range(reg_tapes)?;
    match lower_program_as(core, form) {
        Ok(prog) => run_symbolic_program_with(&prog, OptConfig::for_level(form.level()), reg_tapes, caps),
        Err(e) => Ok(SymbolicRun::LowerError(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::test_fixtures::symbolic_text;
    use crate::value::{MAX_PRINT_NODES, format_value_capped};

    const CAPS: TmCaps = TmCaps { steps: 10_000, cells: 10_000 };
    const NO_ANSWER: RunFailure = RunFailure::Decode(DecodeFailure::Mismatch);
    const SHAPE: &str = "Shape\nenum Shape { Dot, Square(Nat) }";
    const POINT: &str = "Point\nstruct Point { x: Nat, y: Nat }";

    /// The machine and the result type of the file `text`.
    fn read(text: &str) -> (Machine, Ty) {
        let (document, _) = parse_symbolic_nav(text);
        assert_eq!(document.diagnostics, [], "{text}");
        (document.machine.expect("a machine"), document.result.expect("a result type"))
    }

    /// What `redextape run` prints for the file `text`, or why it has no answer.
    fn answer(text: &str) -> Result<String, RunFailure> {
        let (machine, result) = read(text);
        let value = value_of_run(&machine, &result, &simulate(&machine, CAPS, &mut |_| {}))?;
        Ok(format_value_capped(&value, &result, MAX_PRINT_NODES).expect("a value small enough to print"))
    }

    /// A file whose machine leaves `cells` on HEAP from cell 0 and `rr` in the register, each a number or `_` for
    /// a blank, and halts. `result` is the `result` line's type, with any declarations on the lines after it.
    fn leaving(result: &str, rr: &str, cells: &[&str]) -> String {
        let mut text = format!(
            "version 3\nencoding symbolic\nreg-tapes 1\narithmetic {ARITHMETIC}\nresult {result}\ntapes rr heap\n\
             start s0\n\n"
        );
        for (i, cell) in cells.iter().enumerate() {
            text += &format!("state s{i}:\n  -> heap := {cell}, move heap R, goto s{}\n", i + 1);
        }
        text + &format!("state s{}:\n  -> rr := {rr}, goto halt\nstate halt: accept\n", cells.len())
    }

    /// `leaving`'s arguments, and what the file answers, or `None` for no answer.
    type Case<'a> = (&'a str, &'a str, &'a [&'a str], Option<&'a str>);

    /// Asserts on every case at once, so that one wrong answer does not hide the next.
    #[track_caller]
    fn check(cases: &[Case<'_>]) {
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|&(result, rr, cells, want)| {
                let got = answer(&leaving(result, rr, cells));
                (got.as_deref().map_err(|&e| e) != want.ok_or(NO_ANSWER))
                    .then(|| format!("{result:?} from rr {rr} and heap {cells:?}: {got:?}, not {want:?}"))
            })
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The table under "Reading the answer" in `tm/symbolic/syntax.rs`, a line of it or more to a case.
    #[test]
    fn a_halted_run_answers_at_its_result_type() {
        check(&[
            ("Nat", "18446744073709551615", &[], Some("18446744073709551615")),
            ("Int", "18446744073709551614", &[], Some("-2")),
            ("Int", "-2", &[], Some("-2")),
            ("Bool", "0", &[], Some("false")),
            ("Bool", "1", &[], Some("true")),
            ("Unit", "9", &[], Some("()")),
            ("Char", "955", &[], Some("'λ'")),
            ("List<Int>", "0", &[], Some("[]")),
            ("List<Int>", "2", &["-1", "0", "4", "1"], Some("[4, -1]")),
            ("String", "2", &["105", "0", "104", "1"], Some("\"hi\"")),
            ("(Nat, Bool)", "1", &["7", "2", "1", "0"], Some("(7, true)")),
            (SHAPE, "1", &["0", "0"], Some("Dot")),
            (SHAPE, "2", &["5", "0", "1", "1"], Some("Square(5)")),
            (POINT, "2", &["5", "0", "3", "1"], Some("Point { x: 3, y: 5 }")),
            ("(Nat) -> Nat", "1", &["0", "0"], Some("<fn>")),
            // One that captured 9, and one in a list.
            ("(Nat) -> Nat", "2", &["9", "0", "0", "1"], Some("<fn>")),
            ("List<(Nat) -> Nat>", "2", &["0", "0", "1", "0"], Some("[<fn>]")),
        ]);
    }

    /// The HEAP cells the file `text`'s answer reaches.
    fn lit(text: &str) -> Vec<(usize, usize)> {
        let (machine, result) = read(text);
        result_heap_runs(&machine, &simulate(&machine, CAPS, &mut |_| {}).tapes, &result)
    }

    #[test]
    fn an_answers_pairs_are_runs_of_heap_cells() {
        /// `leaving`'s arguments, and the runs.
        type Reach<'a> = (&'a str, &'a str, &'a [&'a str], &'a [(usize, usize)]);
        let cases: [Reach<'_>; 8] = [
            ("Nat", "1", &["7", "0"], &[]),
            ("List<Nat>", "0", &["7", "0"], &[]),
            ("(Nat) -> Nat", "1", &["0", "0"], &[]),
            ("List<Nat>", "2", &["7", "0", "8", "0"], &[(2, 4)]),
            // Pairs side by side are one run, and one the answer passes over parts two.
            ("List<Nat>", "2", &["7", "0", "8", "1"], &[(0, 4)]),
            ("List<Nat>", "3", &["7", "0", "9", "0", "8", "1"], &[(0, 2), (4, 6)]),
            ("String", "2", &["105", "0", "104", "1"], &[(0, 4)]),
            (SHAPE, "3", &["5", "0", "6", "0", "1", "1"], &[(0, 2), (4, 6)]),
        ];
        for (result, rr, cells, want) in cases {
            assert_eq!(lit(&leaving(result, rr, cells)), want, "{result:?} from rr {rr} and heap {cells:?}");
        }
    }

    /// A frame counts HEAP's cells from the leftmost one its head has visited, which here is the one before cell 0.
    #[test]
    fn an_answers_pairs_are_counted_as_a_frame_counts_them() {
        let text = leaving("List<Nat>", "2", &["7", "0", "8", "0"]).replace("start s0", "start left")
            + "state left:\n  -> move heap L, goto right\nstate right:\n  -> move heap R, goto s0\n";
        assert_eq!(answer(&text).as_deref(), Ok("[8]"));
        assert_eq!(lit(&text), [(3, 5)]);
    }

    /// A pair with a cell that is no number is no obstacle to an answer that does not reach it, wherever it stands
    /// on HEAP, and every pair keeps its number.
    #[test]
    fn a_broken_pair_the_answer_does_not_reach_changes_nothing() {
        check(&[
            ("List<Nat>", "2", &["_", "0", "7", "0"], Some("[7]")),
            ("List<Nat>", "2", &["3", "_", "7", "0"], Some("[7]")),
            ("List<Nat>", "2", &["_", "_", "7", "0"], Some("[7]")),
            ("List<Nat>", "3", &["8", "0", "_", "_", "7", "1"], Some("[7, 8]")),
            ("List<Nat>", "1", &["7", "0", "_", "0"], Some("[7]")),
            ("List<Nat>", "1", &["7", "0", "9"], Some("[7]")),
            ("(Nat, Nat)", "3", &["_", "0", "8", "0", "7", "2"], Some("(7, 8)")),
            (SHAPE, "3", &["_", "0", "8", "0", "1", "2"], Some("Square(8)")),
            ("(Nat) -> Nat", "2", &["_", "_", "0", "0"], Some("<fn>")),
        ]);
    }

    /// Every type refuses a broken pair it does reach, `Unit` and a function included, whose cells say nothing a
    /// reader would print.
    #[test]
    fn a_broken_pair_the_answer_reaches_is_no_answer() {
        check(&[
            ("List<Nat>", "1", &["_", "0"], None),
            ("List<Nat>", "1", &["7", "_"], None),
            ("List<Nat>", "1", &["7"], None),
            ("List<Nat>", "2", &["_", "0", "7", "1"], None),
            ("List<Unit>", "1", &["_", "0"], None),
            ("String", "1", &["_", "0"], None),
            ("(Nat, Nat)", "2", &["_", "0", "7", "1"], None),
            (SHAPE, "1", &["_", "0"], None),
            (SHAPE, "1", &["0", "_"], None),
            (POINT, "2", &["_", "0", "7", "1"], None),
            ("(Nat) -> Nat", "1", &["_", "0"], None),
            ("(Nat) -> Nat", "1", &["0", "_"], None),
            ("(Nat) -> Nat", "2", &["_", "0", "0", "1"], None),
        ]);
    }

    /// The other words that do not fit their type, the format's own examples among them.
    #[test]
    fn a_word_that_does_not_fit_its_type_is_no_answer() {
        check(&[
            ("Bool", "2", &[], None),
            ("Bool", "-1", &[], None),
            // A pair whose tail is itself, and two that lead to each other.
            ("List<Nat>", "1", &["7", "1"], None),
            ("List<Nat>", "1", &["7", "2", "8", "1"], None),
            // Pairs past the end of HEAP.
            ("List<Nat>", "1", &[], None),
            ("List<Nat>", "3", &["7", "0", "8", "1"], None),
            ("List<Nat>", "18446744073709551615", &["7", "0"], None),
            // One part too few, one too many, and none.
            ("(Nat, Nat)", "1", &["7", "0"], None),
            ("(Nat, Nat)", "3", &["7", "0", "8", "1", "9", "2"], None),
            ("(Nat, Nat)", "0", &[], None),
            (POINT, "1", &["7", "0"], None),
            (POINT, "3", &["7", "0", "8", "1", "9", "2"], None),
            // No third variant, a `Dot` with a field and a `Square` without one.
            (SHAPE, "1", &["2", "0"], None),
            (SHAPE, "2", &["5", "0", "0", "1"], None),
            (SHAPE, "1", &["1", "0"], None),
            // A function is a pair, which 0 is not, and what it captured is a list.
            ("(Nat) -> Nat", "0", &["0", "0"], None),
            ("(Nat) -> Nat", "2", &["0", "0"], None),
            ("(Nat) -> Nat", "1", &["0", "1"], None),
            ("(Nat) -> Nat", "1", &["0", "9"], None),
        ]);
    }

    /// Never a silent 0, nor `Unit`, which any number is.
    #[test]
    fn a_result_register_without_a_number_is_no_answer() {
        for result in ["Nat", "Int", "Bool", "Unit", "Char", "String", "List<Nat>", "(Nat, Nat)", "(Nat) -> Nat"] {
            assert_eq!(answer(&leaving(result, "_", &["0", "0"])), Err(NO_ANSWER), "{result}");
        }
        // No rule can write the mark, so the run's tapes are exchanged to leave one in `rr`'s cell.
        let machine = Machine {
            tapes: vec![TapeRole::Reg(Reg::Rr), TapeRole::Box],
            states: vec![State { name: "halt".to_string(), accept: true, rules: Vec::new() }],
            start: 0,
        };
        let mut end = simulate(&machine, CAPS, &mut |_| {});
        end.tapes.swap(0, 1);
        assert_eq!(end.tapes[0].cell(0), Cell::Mark);
        assert_eq!(value_of_run(&machine, &Ty::Nat, &end), Err(NO_ANSWER));
    }

    /// `rr` may share its tape, whose head may have ended on another register's cell.
    #[test]
    fn the_answer_is_found_on_a_shared_tape_wherever_the_head_ended() {
        let text = leaving("Nat", "4", &[]).replace("tapes rr heap", "tapes shared(r0 rr r1) heap").replace(
            "-> rr := 4, goto halt",
            "-> move shared R, goto s1\nstate s1:\n  -> shared := 4, move shared R, goto halt",
        );
        assert_eq!(answer(&text), Ok("4".to_string()), "{text}");
    }

    /// A cap comes before the state it stopped in, and `overflow` before what the tapes hold, unless that state
    /// accepts.
    #[test]
    fn a_run_that_caps_or_overflows_has_no_answer() {
        let to_overflow = |last: &str| leaving("Nat", "4", &[]).replace("goto halt", "goto overflow") + last;
        assert_eq!(answer(&to_overflow("state overflow:\n")), Err(RunFailure::Overflow));
        assert_eq!(answer(&to_overflow("state overflow: accept\n")), Ok("4".to_string()));
        assert_eq!(answer(&to_overflow("state overflow:\n  -> goto overflow\n")), Err(RunFailure::HitCap));
        let blank = to_overflow("state overflow:\n").replace("rr := 4", "rr := _");
        assert_eq!(answer(&blank), Err(RunFailure::Overflow));
    }

    /// Files the lowering writes, one for each way a run of one ends.
    #[test]
    fn a_lowered_file_answers_as_its_program_does() {
        for (src, want) in [
            ("let a: Nat = 18446744073709551615; a + 1", Ok("18446744073709551615")),
            ("[1, 2].map(|x| x - 3)", Ok("[-2, -1]")),
            ("|x| x + 1", Ok("<fn>")),
            ("9223372036854775807 + 1", Err(RunFailure::Overflow)),
            ("10 / 0", Err(RunFailure::HitCap)),
        ] {
            for form in [RxmForm::AsBuilt, RxmForm::Optimized] {
                let got = answer(&symbolic_text(src, form));
                assert_eq!(got.as_deref().map_err(|&e| e), want, "{src} {form:?}");
            }
        }
    }
}
