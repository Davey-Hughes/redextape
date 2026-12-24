//! The machine flags `run` and `emit` share, `--encoding` and `--reg-tapes`, and what both commands say of
//! the Turing machine or the λ term a program lowers to.

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use redextape_core::lambda;
use redextape_core::tm::symbolic::{MAX_REG_TAPES, RegTapes};
use redextape_core::tm::{LowerError, MachineKind};

/// The encoding `run --backend tm` uses when `--encoding` is not passed, and `emit --lang tm` when `emit.encoding`
/// is not set either. `run` does not read `emit.encoding`.
pub const DEFAULT_ENCODING: MachineKind = MachineKind::Binary;

/// What `run` and `emit` tell a user whose number outgrew binary's widest field. Both take the flag it names.
pub(crate) const SYMBOLIC_HAS_NO_FIELD: &str =
    "`--encoding symbolic` keeps whole numbers in its cells, so it has no field to outgrow";

/// Clap value parser for `--encoding`. The values are core's `MachineKind::ALL` by core's names, which
/// `emit.encoding` and a `.tm` file's `encoding` line use too: one set of names for a user to learn.
pub fn encoding_arg() -> impl TypedValueParser<Value = MachineKind> {
    let values = MachineKind::ALL.iter().map(|&kind| PossibleValue::new(kind.name()).help(encoding_help(kind)));
    PossibleValuesParser::new(values).try_map(|name| MachineKind::parse(&name).ok_or("not an encoding"))
}

/// What `--help` says of each `--encoding` value.
fn encoding_help(kind: MachineKind) -> &'static str {
    match kind {
        MachineKind::Unary => {
            "One cell per unit, and the narrowest: the widest field there is holds a `Nat` up to 63, or an \
             `Int` from -32 to 31"
        }
        MachineKind::Binary => {
            "Packed digits. The default. Holds a far larger value in the same field, so it expresses programs \
             unary refuses"
        }
        MachineKind::Symbolic => {
            "A whole 64-bit number in each cell, so there is no field to outgrow, and one step can add or compare \
             two of them"
        }
    }
}

/// Clap value parser for `--reg-tapes`, delegating to core's `RegTapes::parse` as `emit::field_width_arg` does
/// to `FieldWidth::parse`.
///
/// # Errors
///
/// Returns clap's value message naming `auto` and the range when `s` is neither.
pub fn reg_tapes_arg(s: &str) -> Result<RegTapes, String> {
    RegTapes::parse(s)
        .ok_or_else(|| format!("must be auto, or a number in 1..={MAX_REG_TAPES} written in digits alone"))
}

/// The refusal `run` and `emit` give a typed `--reg-tapes` when `kind` is the encoding in effect, or `None` when
/// `kind` takes it.
pub(crate) fn reg_tapes_off_encoding(kind: MachineKind, reg_tapes: Option<RegTapes>) -> Option<String> {
    match kind {
        MachineKind::Unary | MachineKind::Binary => {
            reg_tapes.map(|_| "error: `--reg-tapes` applies to `--encoding symbolic` only".to_owned())
        }
        MachineKind::Symbolic => None,
    }
}

/// What `run` and `emit` say of a program that has no rxm to build a machine from, after `error: `.
pub(crate) fn no_tm_lowering(e: &LowerError) -> String {
    format!("this program has no TM lowering: {e}")
}

/// What `run` and `emit` say of a program that has no λ term, after `error: `.
pub(crate) fn no_lambda_lowering(e: &lambda::LowerError) -> String {
    format!("this program has no lambda lowering: {e}")
}

/// What `run` and `emit` say of a symbolic machine past the state ceiling, after `error: `. A shared tape takes a
/// state for each cell its head crosses, so a count someone asked for is worth raising, and the advice names
/// the setting it came from, as `emit::Width`'s does.
pub(crate) fn symbolic_too_large(tapes: RegTapes, typed: bool) -> String {
    let advice = match (tapes, typed) {
        (RegTapes::Auto, _) => "",
        (RegTapes::Count(_), true) => "\n  fewer register tapes make more states: raise `--reg-tapes`, or drop it",
        (RegTapes::Count(_), false) => {
            "\n  fewer register tapes make more states: raise `emit.reg-tapes`, or set it to 0"
        }
    };
    format!("this program lowers to more than {} TM states{advice}", redextape_core::tm::MAX_MACHINE_STATES)
}

/// The line `run --backend tm`, `emit --lang tm`'s fitting note and `--reduce`'s cap refusal add when a
/// source machine stops at `TM_DEFAULT_CAPS`, for a program `Program.curried` says was lowered curried.
/// Only there: an artifact, λ, any other failure and rxML source that split nothing get none.
pub(crate) const CURRIED_HINT: &str = "  this rxML program was lowered curried, one argument per call; \
     `--ml-currying all-at-once` passes a function all its arguments in one call, which can cost a machine far \
     fewer steps";

/// `CURRIED_HINT` on its own line when `curried`, and nothing otherwise.
pub(crate) fn write_curried_hint(err: &mut impl std::io::Write, curried: bool) -> std::io::Result<()> {
    if curried { writeln!(err, "{CURRIED_HINT}") } else { Ok(()) }
}

/// What `run --backend tm` and `emit --lang tm` say of `TmRun::TooLarge` for `prog`, the rxm program the
/// machine was refused for, after `error: `. The variant does not say which bound refused it, so this asks
/// `refused_before_building`: a program one of the four pre-checked bounds refused never reached the
/// state ceiling, so it gets the sentence that names those four and not the ceiling, whose figure would
/// be false for it. Every other `TooLarge` these
/// commands meet is the ceiling's (`main` refuses a pinned width out of range before either runs), and
/// keeps its sentence.
pub(crate) fn tm_too_large(prog: &redextape_core::tm::Program) -> String {
    if redextape_core::tm::refused_before_building(prog) {
        format!(
            "the TM backend refuses this program: its register file, call-frame bank, `*` count (over {}) \
             or `/` and `%` count (over {}) is too large",
            redextape_core::tm::lower_tm::MAX_MUL_INSTRS,
            redextape_core::tm::lower_tm::MAX_DIV_INSTRS
        )
    } else {
        format!(
            "this program lowers to more than {} TM states\n  the ceiling is `MAX_MACHINE_STATES`, and a short \
             program can reach it, because one operation can take thousands of states",
            redextape_core::tm::MAX_MACHINE_STATES
        )
    }
}
