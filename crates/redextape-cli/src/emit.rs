//! `redextape emit` — compile a program to a backend text form or an executable.
//!
//! **`tm`, `lambda` AND `rxm` ROUND-TRIP; `tm` AND `rxm` ARE ALSO EXECUTABLE.** `tm` re-parses through
//! `parse_tm_file`, `lambda` through `parse_lambda` and `rxm` through `parse_rxm`. `redextape run`
//! executes an emitted `.tm` or `.rxm` file directly; a `.rxlambda` file carries no result type to decode
//! against, so it stays read-only from the command line. The rxm target writes a header comment naming the
//! function that reads it back.
//!
//! `clif` and `llvm` write the IR of the native code, in the text Cranelift and LLVM read, and `asm` lists
//! the code itself. Nothing in this tool reads a `clif`, `llvm` or `asm` listing back, and a file named as one is
//! refused as input. `exe` links that code into a program of its own.

use crate::exe;
use crate::form::Form;
use crate::input::{Input, write_output};
use crate::listing::{Syntax, asm_text, clif_text, llvm_listing_text};
use crate::machine::{
    DEFAULT_ENCODING, SYMBOLIC_HAS_NO_FIELD, no_lambda_lowering, no_tm_lowering, reg_tapes_off_encoding,
    symbolic_too_large, tm_too_large, write_curried_hint,
};
use crate::native::no_native_code;
use crate::opt::OptRequest;
use crate::report;
use redextape_core::flags::{CraneliftOpt, FieldWidth, Target};
use redextape_core::tm::reduction::check_reducible;
use redextape_core::tm::symbolic::{RegTapes, lower_for, print_symbolic};
use redextape_core::tm::{
    EncodingKind, LowerError, MachineKind, OptConfig, PINNED_FIELD_WIDTHS, Program, ReduceError, StageKind,
};
use std::path::Path;

/// What to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Lang {
    /// A complete self-describing Turing machine, header included, that `redextape run` executes.
    Tm,
    /// The λ-calculus lowering of the program, which the editor grammar reads.
    Lambda,
    /// The register-machine lowering, which `redextape run` executes.
    Rxm,
    /// Cranelift's IR, from which `redextape run --backend native` makes machine code.
    Clif,
    /// The LLVM IR of the same program, before any of LLVM's own passes. It needs no LLVM.
    Llvm,
    /// The machine code Cranelift makes from the program, as x86-64 or arm64 assembly.
    Asm,
    /// An executable for this kind of computer, which prints the program's value. It needs `-o`, and to be linked it
    /// needs a C compiler, `cargo` and the checkout this command was built from.
    Exe,
}

/// The rxm form's emitted header comment. It names the command that runs it, because a file that states
/// what opens it is worth more than a bare listing.
const RXM_PREAMBLE: &str = "\
; rxm listing, run by `redextape run`.
";

pub enum Outcome {
    Emitted,
    ProgramFailed,
    ToolFailed,
}

/// The `[emit]` defaults a flag may override. Three values rather than a `&Config` so this module
/// still knows nothing about the config file's shape or how it was discovered.
#[derive(Clone, Copy, Debug, Default)]
pub struct Defaults {
    /// `None` when the config file names no encoding, and not `DEFAULT_ENCODING`: a refusal that turns on
    /// the encoding says when the file chose it.
    pub encoding: Option<MachineKind>,
    pub field_width: usize,
    pub reg_tapes: RegTapes,
}

/// The TM field width in effect, and — when it was pinned — WHICH setting pinned it.
///
/// **THE NUMBER ALONE IS NOT ENOUGH, WHICH IS THE WHOLE REASON THIS IS NOT A `usize`.** `4` reaches
/// `emit_tm` identically whether it was typed as `--field-width 4` or read from a config file's
/// `emit.field-width`, and the two users need different sentences: one can drop a flag they just
/// typed, the other has to be told a file they may not have written is in effect at all. A refusal
/// that names neither sends both of them looking at `--encoding` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    /// No pin. The fitting search runs: `MIN_FIELD_WIDTH`, doubling, to at most `MAX_FIELD_WIDTH`.
    AutoFit,
    /// `--field-width N` was typed, with `N` not the auto-fit sentinel.
    Flag(usize),
    /// No flag, and the config file's `emit.field-width` is not the auto-fit sentinel.
    Config(usize),
}

impl Width {
    /// Flag > config > default, with `Auto` (from `auto` or `0`) or configured `0` meaning
    /// auto-fit — the search is a value of the setting, not an absence of it, so `--field-width
    /// auto` or `--field-width 0` is a request for the search and not a pin at zero.
    fn resolve(flag: Option<FieldWidth>, configured: usize) -> Self {
        match (flag, configured) {
            (Some(FieldWidth::Auto), _) | (None, 0) => Width::AutoFit,
            (Some(FieldWidth::Pinned(n)), _) => Width::Flag(n),
            (None, n) => Width::Config(n),
        }
    }
}

/// Clap value parser for `--field-width`, delegating to core's `FieldWidth::parse` so `auto`, `0`
/// and `PINNED_FIELD_WIDTHS` share one definition with view flags.
///
/// # Errors
///
/// Returns clap's value message naming `auto`, `0` and the `PINNED_FIELD_WIDTHS` range when `s`
/// parses as none of them.
pub fn field_width_arg(s: &str) -> Result<FieldWidth, String> {
    FieldWidth::parse(s).ok_or_else(|| {
        let (lo, hi) = PINNED_FIELD_WIDTHS.into_inner();
        format!("must be auto or 0 (auto-fit), or a number in {lo}..={hi} written in digits alone")
    })
}

/// The machine `--lang tm` builds, with the settings its kind takes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TmTarget {
    /// `stages` is `--reduce`'s list, or `None` when it was not passed.
    Char { encoding: EncodingKind, width: Width, stages: Option<Vec<StageKind>> },
    /// `typed` is whether `--reg-tapes` asked for `tapes`, rather than the config file or no one.
    Symbolic { tapes: RegTapes, typed: bool },
}

/// What `emit` was asked for: the flags as the user typed them, and the defaults to fall back on.
///
/// **THE FLAGS STAY APART FROM THE DEFAULTS, AND THAT SEPARATION IS THE WHOLE POINT OF THIS STRUCT.**
/// `run`'s guard has to distinguish "the user typed `--encoding`" from "a value is in effect", and
/// merging the two before the guard loses the difference. Keeping them in different fields makes the wrong
/// version hard to write by accident.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options<'a> {
    /// `--encoding`, or `None` when it was not passed.
    pub encoding: Option<MachineKind>,
    /// `--field-width`, or `None` when it was not passed.
    pub field_width: Option<FieldWidth>,
    /// `--reg-tapes`, or `None` when it was not passed.
    pub reg_tapes: Option<RegTapes>,
    /// `--reduce`'s list as typed, or `None` when it was not passed. It has no config key.
    pub reduce: Option<&'a str>,
    /// `--cranelift-opt`, or `None` when it was not passed, for the setting the `-O` level gives. It has no
    /// config key.
    pub cranelift_opt: Option<CraneliftOpt>,
    /// `--target`, or `None` when it was not passed. It has no config key.
    pub target: Option<Target>,
    /// `--syntax`, or `None` when it was not passed. It has no config key.
    pub syntax: Option<Syntax>,
    /// `-O`, `--opt`, `--no-opt` and `--optimize`, resolved: the passes the rxm program is compiled
    /// with, and the flag that asked, which `--lang lambda` refuses. It has no config key.
    pub opt: OptRequest,
    /// `[emit]` from `redextape.toml`, or `Defaults::default()` under `--no-config`.
    pub defaults: Defaults,
    /// How the source is parsed: `--ml-currying` over `[ml] currying`, resolved by `form::source_options`.
    /// It changes only rxML source.
    pub source: redextape_core::language::Options,
}

impl Options<'_> {
    /// The encoding in effect: flag > config > `DEFAULT_ENCODING`.
    fn machine(&self) -> MachineKind {
        self.encoding.or(self.defaults.encoding).unwrap_or(DEFAULT_ENCODING)
    }

    /// The machine in effect. A layout setting its kind does not take is a config key here, which is
    /// ignored: `off_target` has refused the flag.
    ///
    /// # Errors
    ///
    /// The refusal for a `--reduce` list that `stage_list` does not take.
    fn tm_target(&self) -> Result<TmTarget, String> {
        let char_target = |encoding| {
            let width = Width::resolve(self.field_width, self.defaults.field_width);
            let stages = self.reduce.map(stage_list).transpose()?;
            Ok(TmTarget::Char { encoding, width, stages })
        };
        match self.machine() {
            MachineKind::Unary => char_target(EncodingKind::Unary),
            MachineKind::Binary => char_target(EncodingKind::Binary),
            MachineKind::Symbolic => Ok(TmTarget::Symbolic {
                tapes: self.reg_tapes.unwrap_or(self.defaults.reg_tapes),
                typed: self.reg_tapes.is_some(),
            }),
        }
    }
}

/// The refusal for a flag `lang`, or the encoding in effect, does not accept, or `None` when every typed
/// flag applies. Checked before any input is read, so `flags_agreement` can compare `clap` plus this check
/// against `redextape_core::flags::parse_line`.
#[must_use]
pub fn off_target(lang: Lang, opts: &Options<'_>) -> Option<String> {
    if lang != Lang::Tm {
        if opts.encoding.is_some() {
            return Some("error: `--encoding` applies to `--lang tm` only".to_owned());
        }
        if opts.field_width.is_some() {
            return Some("error: `--field-width` applies to `--lang tm` only".to_owned());
        }
        if opts.reg_tapes.is_some() {
            return Some("error: `--reg-tapes` applies to `--lang tm` only".to_owned());
        }
        if opts.reduce.is_some() {
            return Some("error: `--reduce` applies to `--lang tm` only".to_owned());
        }
    }
    if !matches!(lang, Lang::Clif | Lang::Asm | Lang::Exe) && opts.cranelift_opt.is_some() {
        return Some(
            "error: `--cranelift-opt` applies to `--lang clif`, `--lang asm` and `--lang exe` only".to_owned(),
        );
    }
    if lang != Lang::Asm {
        if opts.target.is_some() {
            return Some("error: `--target` applies to `--lang asm` only".to_owned());
        }
        if opts.syntax.is_some() {
            return Some("error: `--syntax` applies to `--lang asm` only".to_owned());
        }
    }
    match lang {
        Lang::Tm => off_encoding(opts),
        Lang::Lambda => opts.opt.first_flag.map(|flag| format!("error: `{flag}` does not apply to `--lang lambda`")),
        // It takes `live-frames`, which can change the rxm program where `cycle-copies` runs too.
        Lang::Rxm => None,
        Lang::Clif => machine_only(opts, "--lang clif"),
        Lang::Llvm => machine_only(opts, "--lang llvm"),
        Lang::Asm => off_syntax(opts).or_else(|| machine_only(opts, "--lang asm")),
        Lang::Exe => machine_only(opts, "--lang exe"),
    }
}

/// The refusal of a typed `--syntax` for a target whose assembly has one syntax.
fn off_syntax(opts: &Options<'_>) -> Option<String> {
    match opts.target.unwrap_or_default() {
        Target::X86_64 => None,
        Target::Arm64 => opts.syntax.map(|_| "error: `--syntax` applies to `--target x86-64` only".to_owned()),
    }
}

/// The refusal of a typed `live-frames` for `target`, which builds no Turing machine.
fn machine_only(opts: &Options<'_>, target: &str) -> Option<String> {
    opts.opt.machine_only_refusal(target).map(|refusal| format!("error: {refusal}"))
}

/// `off_target` for `--lang tm`'s flags and the encoding in effect. When the config file chose that
/// encoding the refusal says so, since nothing on the command line does.
fn off_encoding(opts: &Options<'_>) -> Option<String> {
    let kind = opts.machine();
    let layout = match kind {
        MachineKind::Unary | MachineKind::Binary => reg_tapes_off_encoding(kind, opts.reg_tapes),
        MachineKind::Symbolic => opts.field_width.is_some().then(|| {
            "error: `--field-width` does not apply to the symbolic machine, whose cells hold whole numbers".to_owned()
        }),
    };
    let refusal = layout.or_else(|| {
        let why = opts.reduce.and_then(|_| check_reducible(kind).err())?;
        Some(format!("error: `--reduce` does not apply to the {} machine: {why}", why.kind.name()))
    })?;
    let configured = opts.encoding.is_none() && opts.defaults.encoding.is_some();
    Some(if configured { format!("{refusal}\n  the encoding is the config file's `emit.encoding`") } else { refusal })
}

/// Compile `input` to `lang` and write it to `dest`, or to `out` when `dest` is `None`.
///
/// # Errors
///
/// Only `io::Error` from writing. Program and tool failures are `Outcome`s — see `run.rs`'s module
/// doc for the whose-fault-is-it rule both commands share.
#[allow(clippy::too_many_lines, reason = "each flag is refused here, before the input is read")]
pub fn run(
    input: &Input,
    lang: Lang,
    opts: Options<'_>,
    dest: Option<&Path>,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    // Before the read, so the answer does not depend on the file's content: compiled output is
    // refused for what it is, not for the lexer errors it would raise as a program at exit 1.
    if let Input::Path(p) = input
        && let Some(noun) = Form::compiled_noun(p)
    {
        writeln!(
            err,
            "error: `{}` is already {noun}, which `emit` does not take\n  \
             `emit` takes `.rxt`, `.rxc` and `.rxml` source, and this file is compiled output\n  \
             to emit another target, pass `emit` the program this file was compiled from",
            input.label()
        )?;
        return Ok(Outcome::ToolFailed);
    }
    // **`Option`, NOT A `default_value_t`, AND THAT IS THE WHOLE POINT.** Once clap fills a default
    // in, an explicitly passed `--encoding binary` and an omitted flag arrive here as the same value,
    // so only an `Option` can tell them apart.
    //
    // **THE CONFIG LAYER CAN RE-ENTER THAT SAME BUG ONE LEVEL UP, AND THIS IS WHERE IT DOES NOT.**
    // Both guards test whether the FLAG was typed. A config-set value merged in before them would
    // make `emit --lang lambda` exit 2 for every user whose repository configures an encoding — a
    // config file must never trip THIS GUARD on a command line that used to work.
    //
    // Scoped to the guard: a config file CAN make a previously-working command line fail, and
    // `emit.field-width` is how. Pinning a width refuses programs auto-fit accepts — that is the point
    // of the key — so `field-width = 4` turns a working `emit --lang tm` into an exit 2, and the
    // refusal names the key so the cause is visible. What must never happen is a refusal about a flag
    // nobody typed, which is this branch.
    if let Some(refusal) = off_target(lang, &opts) {
        writeln!(err, "{refusal}")?;
        return Ok(Outcome::ToolFailed);
    }
    if lang == Lang::Exe && dest.is_none() {
        writeln!(err, "error: `--lang exe` needs `-o PATH`: an executable is not written to standard output")?;
        return Ok(Outcome::ToolFailed);
    }
    let opt = opts.opt.config;
    // AFTER the guard, never before, as the comment above says. And before the input is read, so a
    // `--reduce` list that can never be valid costs nothing.
    let tm_target = match opts.tm_target() {
        Ok(target) => target,
        Err(refusal) => {
            writeln!(err, "{refusal}")?;
            return Ok(Outcome::ToolFailed);
        }
    };
    let src = match input.read() {
        Ok(s) => s,
        Err(e) => {
            writeln!(err, "{e}")?;
            return Ok(Outcome::ToolFailed);
        }
    };
    let label = input.label();
    let language = crate::form::source_language(input);
    let (diagnostics, front) = redextape_core::front_end_with(language, opts.source, &src);
    let Some(front) = front else {
        report::render(err, &label, &src, &diagnostics, color)?;
        return Ok(Outcome::ProgramFailed);
    };
    let (core, ty, curried) = (front.prepared.into_core(), front.result_type, front.program.curried);
    let contents = match lang {
        Lang::Tm => match emit_tm(language, &core, opt, ty, tm_target, curried, err)? {
            Some(t) => t.into_bytes(),
            None => return Ok(Outcome::ToolFailed),
        },
        Lang::Lambda => match redextape_core::lambda::lower(&core) {
            Ok(term) => {
                // The printer stops at this depth, and what it had written by then can read back as a
                // shorter term: no file is better than that one.
                let depth = redextape_core::lambda::reduce::MAX_TERM_DEPTH;
                let (text, _, cut) = redextape_core::lambda::print_lambda_capped(&term, usize::MAX, depth);
                if cut.is_some() {
                    writeln!(
                        err,
                        "error: this program's λ-term nests past {depth} levels (`MAX_TERM_DEPTH`), deeper than \
                         `--lang lambda` writes"
                    )?;
                    return Ok(Outcome::ToolFailed);
                }
                format!("{text}\n").into_bytes()
            }
            Err(e) => {
                writeln!(err, "error: {}", no_lambda_lowering(&e))?;
                return Ok(Outcome::ToolFailed);
            }
        },
        // `lower_program_with`, not bare `lower_rxm`: it defunctionalizes a higher-order program `lower_rxm`
        // refuses, the same lowering `emit --lang tm` and `run --backend tm` build their machines
        // from, so a program those accept emits as rxm too.
        Lang::Rxm => {
            // Refused before lowering, as `--lang tm` refuses: `run` will not read a listing with no
            // `result` line, so a file without one is not worth writing. `RxmHeader::for_type` is the
            // check because it is the one place a header is built from a program's type, so this file
            // and the grammar check's headered corpus agree on which types get one.
            let Some(header) = redextape_core::tm::RxmHeader::for_type(&ty) else {
                let grounded = redextape_core::ty::ground(ty);
                write_undecodable_result(language, err, "rxm", "an rxm file's", RESULT_LINE, &grounded)?;
                return Ok(Outcome::ToolFailed);
            };
            match redextape_core::tm::lower_program_with(&core, opt) {
                Ok(prog) => {
                    format!("{RXM_PREAMBLE}{}", redextape_core::tm::print_rxm_with(&prog, &header)).into_bytes()
                }
                Err(e) => {
                    writeln!(err, "error: this program has no rxm lowering: {e}")?;
                    return Ok(Outcome::ToolFailed);
                }
            }
        }
        Lang::Clif => {
            let cranelift = opts.opt.cranelift(opts.cranelift_opt);
            match emit_native(&core, opt, |prog| clif_text(prog, cranelift), err)? {
                Some(t) => t.into_bytes(),
                None => return Ok(Outcome::ToolFailed),
            }
        }
        Lang::Llvm => match emit_native(&core, opt, llvm_listing_text, err)? {
            Some(t) => t.into_bytes(),
            None => return Ok(Outcome::ToolFailed),
        },
        Lang::Asm => {
            let cranelift = opts.opt.cranelift(opts.cranelift_opt);
            let (target, syntax) = (opts.target.unwrap_or_default(), opts.syntax.unwrap_or_default());
            match emit_native(&core, opt, |prog| asm_text(prog, cranelift, target, syntax), err)? {
                Some(t) => t.into_bytes(),
                None => return Ok(Outcome::ToolFailed),
            }
        }
        Lang::Exe => {
            let cranelift = opts.opt.cranelift(opts.cranelift_opt);
            match emit_exe(language, &core, opt, ty, cranelift, err)? {
                Some(bytes) => bytes,
                None => return Ok(Outcome::ToolFailed),
            }
        }
    };
    match dest {
        Some(p) => {
            if let Err(e) = write_output(p, &contents, lang == Lang::Exe, out) {
                writeln!(err, "cannot write `{}`: {e}", p.display())?;
                return Ok(Outcome::ToolFailed);
            }
        }
        None => out.write_all(&contents)?,
    }
    Ok(Outcome::Emitted)
}

/// `core` lowered with the passes in `opt` and written by `text`, or `None` after the refusal. A native form names no
/// result type, so it takes a program whose type no `result` line can carry.
fn emit_native(
    core: &redextape_core::core::Core,
    opt: OptConfig,
    text: impl FnOnce(&Program) -> Result<String, LowerError>,
    err: &mut impl std::io::Write,
) -> std::io::Result<Option<String>> {
    match redextape_core::tm::lower_program_with(core, opt).and_then(|prog| text(&prog)) {
        Ok(text) => Ok(Some(text)),
        Err(e) => {
            writeln!(err, "error: {}", no_native_code(&e))?;
            Ok(None)
        }
    }
}

/// `core` lowered with the passes in `opt` and built as an executable, or `None` after the refusal. The executable
/// decodes its result by the type it carries, so it takes the types a `.tm` file's `result` line does.
fn emit_exe(
    language: redextape_core::language::Language,
    core: &redextape_core::core::Core,
    opt: OptConfig,
    ty: redextape_core::ty::Ty,
    cranelift: CraneliftOpt,
    err: &mut impl std::io::Write,
) -> std::io::Result<Option<Vec<u8>>> {
    let ty = redextape_core::ty::ground(ty);
    if !redextape_core::ty::is_decodable_ground(&ty) {
        write_undecodable_result(language, err, "exe", "an executable's", "runtime takes a result type that", &ty)?;
        return Ok(None);
    }
    let built = redextape_core::tm::lower_program_with(core, opt)
        .map_err(|e| no_native_code(&e))
        .and_then(|prog| exe::build(&prog, &ty, language, cranelift));
    match built {
        Ok(bytes) => Ok(Some(bytes)),
        Err(refusal) => {
            writeln!(err, "error: {refusal}")?;
            Ok(None)
        }
    }
}

/// What a `.tm` or `.rxm` file has that a result type must fit, as `write_undecodable_result` words it.
const RESULT_LINE: &str = "`result` line must name a type `run` can decode, which";

/// The refusal `--lang tm`, `--lang rxm` and `--lang exe` share for a result type its reader would not take: `run`
/// decodes either file's result by its `result` line, and an executable's runtime decodes its own by the type it
/// carries, so the three targets refuse the same types in one shape. `takes` is what of `file` limits a type's depth.
///
/// **`grounded` IS PRINTED, NOT THE RAW TYPE.** `ty::show` alone would print a free type variable as
/// `t0` (`ty::show`'s own doc), where `RxmHeader::for_type` and a `.tm` header's own `describe_at`
/// both name the GROUND type. A function's own free variables are grounded too (`ty::ground`'s "a
/// `Fun` stays a `Fun`, its variables grounded like any other"), so a deep list of `|x| x` would
/// otherwise be the one place the tool shows a bare `t0`.
fn write_undecodable_result(
    language: redextape_core::language::Language,
    err: &mut impl std::io::Write,
    lang: &str,
    file: &str,
    takes: &str,
    grounded: &redextape_core::ty::Ty,
) -> std::io::Result<()> {
    use redextape_core::ty::{HeaderTypeError, MAX_TY_DEPTH, check_ground_header_type};
    let shown = language.type_text(grounded);
    writeln!(err, "error: `--lang {lang}` cannot emit a result of type `{shown}`")?;
    match check_ground_header_type(grounded) {
        Err(HeaderTypeError::TooDeep(depth)) => {
            writeln!(err, "  {file} {takes} nests types at most {MAX_TY_DEPTH} deep; this type nests them {depth} deep")
        }
        Err(HeaderTypeError::IncompatibleName(name)) => {
            writeln!(err, "  {file} type declarations cannot represent the name `{name}`")
        }
        _ => writeln!(err, "  {file} type header cannot represent this result and its declarations"),
    }
}

/// `run_tm_described_program_with` rather than `lower_tm`, because only it produces a `TmHeader` — and a `.tm`
/// file without one records the transition function and the start state but not the initial tapes,
/// which is exactly what `run` needs to execute it. The cost is that it SIMULATES, under
/// `TM_DEFAULT_CAPS`.
///
/// **`Ok` DOES NOT MEAN THE FITTING RUN SUCCEEDED**, and reading it as one would write files that
/// answer wrongly at exit 0. `run_tm_described` returns `Ok` for every run that STARTED — `HitCap`
/// and `Overflow` included — because a header records the initial tapes and the decoding recipe,
/// never the answer, so it is complete however the run ended. Only `d.run` separates a machine that
/// is faithful from one that is not; `emit_described` is where that decision lives.
///
/// Under `--reduce` the machine is still fitted and run first, since a reduction starts from that run and is
/// checked against its value; `emit_reduced` decides what is written.
fn emit_tm(
    language: redextape_core::language::Language,
    core: &redextape_core::core::Core,
    opt: OptConfig,
    ty: redextape_core::ty::Ty,
    target: TmTarget,
    // `Program.curried`: a capped fitting run adds `machine::CURRIED_HINT` to its note or refusal.
    curried: bool,
    err: &mut impl std::io::Write,
) -> std::io::Result<Option<String>> {
    // REFUSED BEFORE ANY LOWERING OR SIMULATION — a fact about `ty` alone, knowable before `core` is
    // even touched. A `.tm` file's `result` line names the type `run` will decode the final tapes
    // against, and that line names no type nested past `MAX_TY_DEPTH` (`ty::is_decodable`). A TM header is never
    // optional (it also carries the initial tapes, `TmHeader`'s own doc), so the whole file is refused,
    // the same answer the rxm leg gives through `RxmHeader::for_type`.
    //
    // GROUNDED ONCE: `RxmHeader::for_type` grounds once and asks `ty::is_decodable_ground` of the
    // result it already holds; this does the same. Cloned, not moved: `ty` itself still has to reach
    // the simulation below, ungrounded.
    let grounded = redextape_core::ty::ground(ty.clone());
    if !redextape_core::ty::is_decodable_ground(&grounded) {
        write_undecodable_result(language, err, "tm", "a TM file's", RESULT_LINE, &grounded)?;
        return Ok(None);
    }
    let prog = match redextape_core::tm::lower_program_with(core, opt) {
        Ok(prog) => prog,
        // Nothing was built here, so header construction is not what went wrong.
        Err(e) => {
            writeln!(err, "error: {}", no_tm_lowering(&e))?;
            return Ok(None);
        }
    };
    let (encoding, width, stages) = match target {
        TmTarget::Char { encoding, width, stages } => (encoding, width, stages),
        TmTarget::Symbolic { tapes, typed } => return emit_symbolic(&prog, opt, &grounded, tapes, typed, err),
    };
    // `AutoFit` is the fitting search. A pin skips the search, which can refuse a program the search
    // would have accepted — the whole reason to ask for it, and the reason `Width` carries where the
    // pin came from rather than just its value.
    let caps = redextape_core::tm::TM_DEFAULT_CAPS;
    let described = match width {
        Width::AutoFit => redextape_core::tm::run_tm_described_program_with(&prog, opt, encoding, ty, caps),
        Width::Flag(n) | Width::Config(n) => {
            redextape_core::tm::run_tm_described_program_at_with(&prog, opt, encoding, ty, caps, n)
        }
    };
    match described {
        Ok(d) => match stages {
            Some(stages) => emit_reduced(&d, &stages, encoding, width, curried, err),
            None => emit_described(&d, encoding, width, curried, err),
        },
        Err(redextape_core::tm::TmRun::TooLarge) => {
            writeln!(err, "error: {}", tm_too_large(&prog))?;
            Ok(None)
        }
        // Not reachable as `run_tm_described_program_with` is written — an outcome from a run that started
        // comes back as `Ok`, and the program was lowered above — and spelled out rather than caught by
        // a `_`, so a sixth `TmRun` variant fails to compile here instead of silently landing on this
        // message.
        Err(
            other @ (redextape_core::tm::TmRun::Ran { .. }
            | redextape_core::tm::TmRun::HitCap
            | redextape_core::tm::TmRun::Overflow
            | redextape_core::tm::TmRun::LowerError(_)),
        ) => {
            writeln!(
                err,
                "error: cannot build a self-describing machine for this program: {other:?}\n  \
                 a header needs the initial tapes, which come from fitting and running the machine"
            )?;
            Ok(None)
        }
    }
}

/// The symbolic machine for `prog`, whose result has the ground type `ty`, printed.
///
/// **IT IS NOT RUN FIRST.** A char machine is, because its width comes from that run. This one has no width,
/// so a program that never halts is written with no note, as `--lang rxm` writes one.
fn emit_symbolic(
    prog: &redextape_core::tm::Program,
    opt: OptConfig,
    ty: &redextape_core::ty::Ty,
    tapes: RegTapes,
    typed: bool,
    err: &mut impl std::io::Write,
) -> std::io::Result<Option<String>> {
    match lower_for(prog, opt, tapes) {
        Ok(Some(lowering)) => return Ok(Some(print_symbolic(&lowering.machine, ty))),
        Ok(None) => writeln!(err, "error: {}", symbolic_too_large(tapes, typed))?,
        // `machine::reg_tapes_arg` and `config::validate` refuse a count out of range before this.
        Err(e) => writeln!(err, "error: {e}")?,
    }
    Ok(None)
}

/// **THE FITTING RUN'S OUTCOME DECIDES WHETHER THE FILE MAY BE WRITTEN AT ALL**, and the three
/// answers are genuinely different:
///
/// * `Ran` — emit, silently.
/// * `HitCap` — emit, and say so. The file describes exactly the machine that was built at the width
///   that was fitted, so it is faithful; it will simply meet the same cap when `run` simulates it.
/// * `Overflow` — REFUSE, as `refuse_overflow` words it. The machine halts in its `overflow` state on
///   truncated fields, which `value_of_run` refuses to read: the file could never give an answer. Exit 2
///   under the whose-fault-is-it rule, since the tool cannot say that the program is at fault.
fn emit_described(
    d: &redextape_core::tm::DescribedRun,
    encoding: EncodingKind,
    width: Width,
    curried: bool,
    err: &mut impl std::io::Write,
) -> std::io::Result<Option<String>> {
    match d.run {
        redextape_core::tm::TmRun::Ran { .. } => Ok(Some(redextape_core::tm::print_tm_with(&d.machine, &d.header))),
        redextape_core::tm::TmRun::HitCap => {
            writeln!(
                err,
                "note: the fitting run did not halt within {} steps or {} tape cells (`TM_DEFAULT_CAPS`)\n  \
                 the file is written and is faithful — a header records the INITIAL tapes and the decoding \
                 recipe, never the answer —\n  \
                 but `redextape run` will meet the same cap on it and exit 1",
                redextape_core::tm::TM_DEFAULT_CAPS.steps,
                redextape_core::tm::TM_DEFAULT_CAPS.cells
            )?;
            write_curried_hint(err, curried)?;
            Ok(Some(redextape_core::tm::print_tm_with(&d.machine, &d.header)))
        }
        redextape_core::tm::TmRun::Overflow => {
            refuse_overflow(encoding, width, false, err)?;
            Ok(None)
        }
        // `run_tm_described` answers `Err` for a program that never ran, so neither reaches here.
        // Listed rather than caught, for the reason `emit_tm`'s last arm gives.
        redextape_core::tm::TmRun::TooLarge | redextape_core::tm::TmRun::LowerError(_) => {
            writeln!(
                err,
                "error: cannot build a self-describing machine for this program: {:?}\n  \
                 a header needs the initial tapes, which come from fitting and running the machine",
                d.run
            )?;
            Ok(None)
        }
    }
}

/// Writes why the machine of a fitting run that ended in `overflow` is not written.
///
/// **IT SAYS THE PROGRAM MAY BE FINE, NOT THAT IT IS.** A char machine halts there for a number too wide for its
/// field and for a signed result past 64 bits alike, and its run does not tell the two apart. The second is the
/// program's own fault, on every backend.
///
/// **THE PINNED PATH DOES NOT SPEAK THE AUTO-FIT PATH'S SENTENCE.** Under auto-fit the search really
/// does reach `MAX_FIELD_WIDTH`, so "this encoding's widest tape field (64 cells)" is what was tried
/// and an encoding that holds more is the remedy worth naming, unless `reducing` and there is none that
/// `--reduce` takes. Under a pin, 64 is never attempted; the width tried is the one that was pinned, and the
/// setting that pinned it is what the message has to name — `--field-width` when it was typed,
/// `emit.field-width` when a config file supplied it and the user typed nothing at all.
fn refuse_overflow(
    encoding: EncodingKind,
    width: Width,
    reducing: bool,
    err: &mut impl std::io::Write,
) -> std::io::Result<()> {
    let (lo, hi) = (redextape_core::tm::MIN_FIELD_WIDTH, redextape_core::tm::MAX_FIELD_WIDTH);
    // In the auto-fit clause the search DID reach the ceiling, so naming it is true and
    // naming the encoding is the useful remedy. See this function's doc for why the pinned
    // arms say something else entirely.
    let (what, remedy) = match width {
        Width::AutoFit => (
            format!("this encoding's widest tape field ({hi} cells, `MAX_FIELD_WIDTH`)"),
            match (encoding, reducing) {
                (EncodingKind::Unary, _) => "`--encoding binary` holds a far larger value in the same field and may succeed where unary did not",
                (EncodingKind::Binary, false) => SYMBOLIC_HAS_NO_FIELD,
                (EncodingKind::Binary, true) => "no encoding whose cells are single characters holds the number, so there is nothing to reduce; `--encoding symbolic` writes the machine without `--reduce`",
            }
            .to_owned(),
        ),
        Width::Flag(n) => (
            format!("a tape field of width {n}, which is where `--field-width {n}` pinned it"),
            format!(
                "raise `--field-width`, or drop it and let the search fit one: auto-fit starts at {lo} cells and doubles to at most {hi} (`MAX_FIELD_WIDTH`)"
            ),
        ),
        Width::Config(n) => (
            format!(
                "a tape field of width {n}, which is where the config file's `emit.field-width = {n}` pinned it"
            ),
            format!(
                "raise `emit.field-width`, set it to 0 to auto-fit, or override it for this run with `--field-width`: auto-fit starts at {lo} cells and doubles to at most {hi} (`MAX_FIELD_WIDTH`)"
            ),
        ),
    };
    writeln!(
        err,
        "error: no machine was written: {} does not fit {what}\n  \
         the program may be fine, but the machine would halt in its `overflow` state, and `redextape run` \
         would find no value on its tapes and exit 2\n  \
         {remedy}",
        redextape_core::tm::OVERFLOWING_NUMBER
    )
}

/// `emit_described` under `--reduce`. **ONLY A FITTING RUN THAT FINISHED IS REDUCED**, because a reduction
/// is checked against the value the lowered machine computes: an overflow is refused as it is without
/// `--reduce`, except that the advice does not send a reduction to the symbolic machine, and a capped run,
/// which `emit_described` would write, writes nothing here.
fn emit_reduced(
    d: &redextape_core::tm::DescribedRun,
    stages: &[StageKind],
    encoding: EncodingKind,
    width: Width,
    curried: bool,
    err: &mut impl std::io::Write,
) -> std::io::Result<Option<String>> {
    match d.run {
        redextape_core::tm::TmRun::Ran { .. } => {}
        redextape_core::tm::TmRun::HitCap => {
            writeln!(
                err,
                "error: no reduced machine was written: the fitting run did not halt within {} steps or {} tape \
                 cells (`TM_DEFAULT_CAPS`)\n  a reduction is checked against the value the machine computes, and \
                 this run computed none",
                redextape_core::tm::TM_DEFAULT_CAPS.steps,
                redextape_core::tm::TM_DEFAULT_CAPS.cells
            )?;
            write_curried_hint(err, curried)?;
            return Ok(None);
        }
        redextape_core::tm::TmRun::Overflow => {
            refuse_overflow(encoding, width, true, err)?;
            return Ok(None);
        }
        redextape_core::tm::TmRun::TooLarge | redextape_core::tm::TmRun::LowerError(_) => {
            return emit_described(d, encoding, width, curried, err);
        }
    }
    match redextape_core::tm::reduce(d, stages) {
        Ok((machine, header)) => Ok(Some(redextape_core::tm::print_tm_with(&machine, &header))),
        Err(e) => {
            writeln!(err, "error: no reduced machine was written: {}", reduce_refusal(&e))?;
            Ok(None)
        }
    }
}

/// `--reduce`'s list: stage names separated by commas, with spaces around a comma allowed.
///
/// # Errors
///
/// The refusal, unless every name is a stage and the list is one `is_stage_list` admits.
fn stage_list(list: &str) -> Result<Vec<StageKind>, String> {
    let stages = list.split(',').map(|s| StageKind::parse(s.trim())).collect::<Option<Vec<_>>>();
    stages.filter(|stages| redextape_core::tm::is_stage_list(stages)).ok_or_else(|| {
        format!(
            "error: `--reduce` takes stages from `fold, single-tape, two-symbol`, comma-separated, in that order and \
             each at most once; got `{list}`"
        )
    })
}

/// Why `reduce` wrote nothing, as `emit` says it. Every variant is spelled out, so a new one fails to compile
/// here rather than arriving as a `Debug` dump.
fn reduce_refusal(e: &ReduceError) -> String {
    match e {
        // **EACH REFUSAL NAME GETS ITS OWN EXPLANATION, NOT THE STATE CEILING'S.** `name` is one of
        // `reduction.rs`'s five `pub const` refusals, and only `TOO_MANY_STATES` is ever about that
        // ceiling — a left-end collision, an uncovered alphabet or a tape count told to look at a
        // state count is a cause pointing at the wrong mechanism. Matched on the `&str` value rather
        // than the stage that raises it, since `ReduceError::Refused` carries only the name by the
        // time it reaches here. The wildcard keeps the match total: an unrecognized name still gets a
        // sentence, not a panic, if `reduction.rs` ever grows a sixth refusal this arm has not learned.
        ReduceError::Refused(name) => {
            use redextape_core::tm::reduction::{
                ALPHABET_COLLISION, CODE_DOES_NOT_COVER_ALPHABET, LEFT_END_COLLISION, TOO_MANY_STATES, TOO_MANY_TAPES,
            };
            let cause = match *name {
                // `single_tape.rs`'s `to_single_tape_within`, `two_symbol.rs`'s `to_two_symbol_within`
                // and `one_way.rs`'s `to_one_way_within` all refuse under this name, at their own
                // `StateTable`'s ceiling — the one mechanism this explanation was written for.
                TOO_MANY_STATES => format!(
                    "each stage builds at most `MAX_MACHINE_STATES` ({}) states, and refuses a machine it cannot \
                     represent",
                    redextape_core::tm::MAX_MACHINE_STATES
                ),
                // `single_tape.rs`'s `to_single_tape_within`: past `MAX_ENCODABLE_TAPES`, the layout's
                // per-tape head markers would wrap into each other and into its own reserved symbols.
                TOO_MANY_TAPES => format!(
                    "the single-tape layout names each tape with its own marker, and covers at most \
                     `MAX_ENCODABLE_TAPES` ({}) tapes",
                    redextape_core::tm::single_tape::MAX_ENCODABLE_TAPES
                ),
                // `single_tape.rs`'s `layout_collision`: the machine's alphabet, or an initial tape, uses
                // a symbol (a head marker, or `BLANK`/`LEFT`/`RIGHT`) the single-tape layout reserves for
                // itself.
                ALPHABET_COLLISION => "the machine's alphabet, or an initial tape, uses a symbol the single-tape \
                                        layout reserves for its own markers"
                    .to_owned(),
                // `two_symbol.rs`'s `uncovered_symbol`: the `Code` built for this machine has no pattern
                // for one of the symbols in its alphabet, so that symbol has no two-symbol encoding.
                CODE_DOES_NOT_COVER_ALPHABET => {
                    "the code built for this machine has no pattern for one of the symbols in its alphabet".to_owned()
                }
                // `one_way.rs`'s `left_end_collision`: the machine's alphabet already uses `LEFT_END`, the
                // marker the fold plants at the tape's left end, so the fold cannot tell its own marker
                // from the machine's.
                LEFT_END_COLLISION => "the machine's alphabet already uses the marker the fold plants at the \
                                        tape's left end"
                    .to_owned(),
                _ => "this name is not one of core's five documented refusals".to_owned(),
            };
            format!("a stage refused this machine, with `{name}`\n  {cause}")
        }
        ReduceError::LayoutCollision(s) => {
            format!("the symbol `{s}` on this machine or its tapes is one the single-tape layout reserves")
        }
        ReduceError::Layout => "an initial tape cannot be laid out for the reduction".to_owned(),
        // `reduced_file.rs`'s `reduce_within` raises this from four places, and the variant carries no
        // way to tell them apart, so the message names all four rather than blame the step ceiling for
        // a run that never reached it: `pads` (the measuring run), then the step count, the accept
        // check and the value comparison.
        ReduceError::Unverified => format!(
            "the reduction was not verified within {} steps (`MAX_REDUCED_STEPS`): the machine the \
             single-tape stage measures its skeleton from did not halt, or the reduced machine took no \
             step, stopped outside an accept state, or its tapes did not decode to the program's value",
            redextape_core::tm::MAX_REDUCED_STEPS
        ),
        // `run` parses the list and `emit_reduced` checks the run before `reduce` is called, so neither
        // reaches here; they are spelled out for the reason this function's doc gives.
        ReduceError::StageList => "the stage list is not `fold, single-tape, two-symbol` in order".to_owned(),
        ReduceError::NotRan => "the fitting run did not finish".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum;

    use super::*;

    /// Reaches `MAX_FIELD_WIDTH` under unary and still does not fit: `n` counts to 300 and the
    /// widest unary field holds 64 cells. The reference backend answers 300, the unary machine ends in
    /// `Overflow`, and `--encoding binary` emits a machine that answers 300 — so this source
    /// separates "this encoding cannot express it" from "the program is wrong".
    const OVERFLOW_SRC: &str = "let mut i = 0; let mut n = 0; while i < 300 { n = n + 1; i = i + 1; } n";

    /// Own `redextape_test_support::ScratchDir` per case, for the reason `run.rs`'s `run_case` gives:
    /// parallel test threads share a process id, and a shared path makes one test read another's
    /// source. The directory is fully done with by the time this function returns (its content has
    /// already been read into `out`/`err`/`outcome`), so it is safe for `dir` to go out of scope, and
    /// be removed, right here rather than surviving into the caller.
    ///
    /// Takes a whole `Options` so the flag and the config default can be set INDEPENDENTLY — which
    /// is the distinction the pinned refusal message draws, and which `emit_case`'s encoding-only
    /// shape cannot express.
    fn emit_opts(case: &str, src: &str, lang: Lang, opts: Options) -> (String, String, Outcome) {
        let dir = redextape_test_support::ScratchDir::new(&format!("emit-{case}")).unwrap();
        let p = dir.join("p.rxt");
        std::fs::write(&p, src).unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = run(&Input::from_arg(&p), lang, opts, None, &mut out, &mut err, false).unwrap();
        (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap(), outcome)
    }

    /// `emit_opts`, but with a real `dest` path instead of `None` — every other failure-path test above
    /// passes `dest: None`, so their "no file is written" checks see only empty stdout, which every
    /// failure produces regardless of whether something was written to a path nobody gave it. `dest`
    /// lives outside the input's own `ScratchDir` so a caller can inspect it, and possibly pre-populate
    /// it, after this returns.
    fn emit_opts_to(case: &str, src: &str, lang: Lang, opts: Options, dest: &Path) -> (String, Outcome) {
        let dir = redextape_test_support::ScratchDir::new(&format!("emit-{case}")).unwrap();
        let p = dir.join("p.rxt");
        std::fs::write(&p, src).unwrap();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let outcome = run(&Input::from_arg(&p), lang, opts, Some(dest), &mut out, &mut err, false).unwrap();
        assert!(out.is_empty(), "stdout must stay empty once a destination path is given");
        (String::from_utf8(err).unwrap(), outcome)
    }

    /// The common case: no width anywhere, so a test that calls this exercises auto-fit.
    fn emit_case(case: &str, src: &str, lang: Lang, encoding: Option<MachineKind>) -> (String, String, Outcome) {
        emit_opts(case, src, lang, Options { encoding, ..Options::default() })
    }

    /// Values needing more than four cells under unary, so a pin at 4 overflows. The same source
    /// `config_cli.rs` drives the flag case through the real binary with.
    const PIN_SRC: &str = "40 + 2\n";

    /// `Auto` (from `auto` or `0`) or configured `0` is auto-fit, and the flag beats the config —
    /// `FieldWidth::Auto` included, which is the only way to ask for the search back for one
    /// invocation.
    #[test]
    fn the_width_resolves_flag_over_config_with_zero_meaning_auto_fit() {
        assert_eq!(Width::resolve(None, 0), Width::AutoFit, "nothing set anywhere");
        assert_eq!(Width::resolve(Some(FieldWidth::Auto), 0), Width::AutoFit);
        assert_eq!(Width::resolve(Some(FieldWidth::Auto), 8), Width::AutoFit, "a flag auto must beat a config pin");
        assert_eq!(Width::resolve(Some(FieldWidth::Pinned(8)), 0), Width::Flag(8));
        assert_eq!(Width::resolve(Some(FieldWidth::Pinned(8)), 16), Width::Flag(8), "flag beats config");
        assert_eq!(Width::resolve(None, 16), Width::Config(16));
    }

    /// **THE PINNED REFUSAL NAMES THE WIDTH THAT WAS TRIED, NOT ONE THAT NEVER WAS.** Saying the
    /// value did not fit "the widest tape field (64 cells, `MAX_FIELD_WIDTH`)" while the field was
    /// 4 would be false, and suggesting `--encoding binary` would not help: it does not lift a pin.
    /// `--encoding binary --field-width 4` refuses the same program, and
    /// `--encoding binary --field-width 8` emits.
    #[test]
    fn a_pinned_overflow_names_the_width_tried_and_the_flag_that_pinned_it() {
        let encoding = Some(MachineKind::Unary);
        let opts = Options { encoding, field_width: Some(FieldWidth::Pinned(4)), ..Options::default() };
        let (out, err, outcome) = emit_opts("pin-flag", PIN_SRC, Lang::Tm, opts);
        assert_eq!(out, "", "an overflowing program writes no machine, pinned or not");
        assert!(matches!(outcome, Outcome::ToolFailed));
        assert!(err.contains("a tape field of width 4"), "the width actually tried must be named: {err}");
        assert!(err.contains("`--field-width 4` pinned it"), "and the setting that chose it: {err}");
        assert!(err.contains("raise `--field-width`"), "and a remedy that works: {err}");
        assert!(!err.contains("widest tape field"), "64 was never attempted, so it must not be blamed: {err}");
        assert!(!err.contains("--encoding binary"), "the encoding is not what pinned the width: {err}");
    }

    /// The config case is the worse one: the user typed no flag at all, so a message naming
    /// `--field-width` would point at something absent from their command line.
    #[test]
    fn a_config_pinned_overflow_names_the_key_rather_than_a_flag_nobody_typed() {
        let defaults = Defaults { encoding: Some(MachineKind::Unary), field_width: 4, ..Defaults::default() };
        let opts = Options { defaults, ..Options::default() };
        let (out, err, outcome) = emit_opts("pin-config", PIN_SRC, Lang::Tm, opts);
        assert_eq!(out, "");
        assert!(matches!(outcome, Outcome::ToolFailed));
        assert!(err.contains("a tape field of width 4"), "the width actually tried: {err}");
        assert!(err.contains("`emit.field-width = 4`"), "and the KEY, since no flag was typed: {err}");
        assert!(!err.contains("`--field-width 4` pinned it"), "no flag was typed, so none may be blamed: {err}");
        assert!(!err.contains("widest tape field"), "64 was never attempted: {err}");
    }

    /// The emitted file must be a complete, self-describing `.tm` — the property `run` depends on,
    /// since a header-less file records no initial tapes.
    #[test]
    fn emitted_tm_carries_a_header_and_re_parses() {
        let (text, err, outcome) = emit_case("tm", "1 + 2", Lang::Tm, Some(MachineKind::Unary));
        assert!(matches!(outcome, Outcome::Emitted), "stderr: {err}");
        let doc = redextape_core::tm::parse_tm_full(&text);
        assert!(doc.diagnostics.is_empty(), "emitted TM must re-parse cleanly, got: {:?}", doc.diagnostics);
        assert!(doc.machine.is_some(), "emitted TM must carry a machine");
        assert!(doc.header.is_some(), "emitted TM must carry a header, or `run` cannot use it");
    }

    /// A free type variable is written as `Nat` in a `.tm` header too — otherwise `[]` would write
    /// `result List<t1>`, which `parse_tm_full` refuses, so `run` could not read the file `emit`
    /// just wrote.
    #[test]
    fn emitted_tm_of_a_polymorphic_program_re_parses_with_nat() {
        let (text, err, outcome) = emit_case("tm-var", "[]", Lang::Tm, Some(MachineKind::Unary));
        assert!(matches!(outcome, Outcome::Emitted), "stderr: {err}");
        let doc = redextape_core::tm::parse_tm_full(&text);
        assert!(doc.diagnostics.is_empty(), "emitted TM must re-parse cleanly, got: {:?}", doc.diagnostics);
        assert!(text.contains("result List<Nat>\n"), "the variable is written as `Nat`:\n{text}");
        assert_eq!(
            doc.header.map(|h| h.result),
            Some(redextape_core::ty::Ty::List(Box::new(redextape_core::ty::Ty::Nat)))
        );
    }

    /// `|x| x + 1` types as `(Int) -> Int`, and its `.tm` header names that in its `result` line, in
    /// `ty::show`'s form, which `parse_tm_full` reads back: `run` decodes the file's result by it.
    #[test]
    fn a_function_valued_program_is_emitted_as_tm_with_its_type() {
        let (text, err, outcome) = emit_case("tm-fun", "|x| x + 1", Lang::Tm, Some(MachineKind::Unary));
        assert!(matches!(outcome, Outcome::Emitted), "stderr: {err}");
        assert!(text.contains("result (Int) -> Int\n"), "the header names the function type:\n{text}");
        let doc = redextape_core::tm::parse_tm_full(&text);
        assert!(doc.diagnostics.is_empty(), "emitted TM must re-parse cleanly, got: {:?}", doc.diagnostics);
        let fun = redextape_core::ty::Ty::Fun(vec![redextape_core::ty::Ty::Int], Box::new(redextape_core::ty::Ty::Int));
        assert_eq!(doc.header.map(|h| h.result), Some(fun));
    }

    /// **THE HEADER NAMES THE GROUNDED TYPE, NOT THE RAW ONE.** `|x| x`'s own inferred type is
    /// `(t1) -> t1` — a free variable in both a parameter and the result, unconstrained by any use —
    /// and `ty::show` alone would print exactly that (`ty::show`'s own doc: a `Var` prints `t{v}`),
    /// which `parse_ty` refuses. `ty::ground`'s own doc says a `Fun`'s free variables are grounded
    /// exactly like any other's, so the file names `(Nat) -> Nat` and its own reader accepts it.
    #[test]
    fn the_header_names_the_grounded_type_not_a_free_variable() {
        let (text, err, outcome) = emit_case("tm-fun-var", "|x| x", Lang::Tm, Some(MachineKind::Unary));
        assert!(matches!(outcome, Outcome::Emitted), "stderr: {err}");
        // `|x| x` types raw as `(t1) -> t1` — measured; a regression to `ty::show(&ty)` writes
        // exactly that instead, which this positive assertion on the grounded string alone catches.
        assert!(text.contains("result (Nat) -> Nat\n"), "the header must name the GROUNDED type:\n{text}");
        assert!(redextape_core::tm::parse_tm_full(&text).diagnostics.is_empty(), "and re-parse cleanly");
    }

    /// `--encoding` offers every machine kind by core's name for it, and a typed name arrives as that kind.
    #[test]
    fn the_encoding_flag_takes_every_machine_kind() {
        use clap::Parser;
        let typed = |name: &str| {
            let argv = ["redextape", "emit", "p.rxt", "--lang", "tm", "--encoding", name];
            let crate::cli::Command::Emit { encoding, .. } = crate::cli::Cli::try_parse_from(argv)?.command else {
                unreachable!("argv names emit")
            };
            Ok::<_, clap::Error>(encoding)
        };
        for &kind in MachineKind::ALL {
            assert_eq!(typed(kind.name()).unwrap(), Some(kind));
        }
        let refused = typed("ternary").unwrap_err().to_string();
        assert!(refused.contains(&format!("[possible values: {}]", MachineKind::NAMES.join(", "))), "{refused}");
    }

    #[test]
    fn the_binary_encoding_is_selectable_and_differs() {
        let (unary, _, _) = emit_case("enc-u", "1 + 2", Lang::Tm, Some(MachineKind::Unary));
        let (binary, _, _) = emit_case("enc-b", "1 + 2", Lang::Tm, Some(MachineKind::Binary));
        assert!(unary.contains("encoding unary"));
        assert!(binary.contains("encoding binary"));
        assert_ne!(unary, binary);
    }

    /// `emit --lang tm` refuses too many `/` and `%` in `run --backend tm`'s words, naming that count
    /// rather than the state ceiling the program never reached.
    #[test]
    fn too_many_divisions_are_refused_by_their_count_not_the_state_ceiling() {
        let n = redextape_core::tm::lower_tm::MAX_DIV_INSTRS;
        let lets: Vec<String> = (0..=n).map(|i| format!("let x{i} = a / {};", i + 2)).collect();
        let (out, err, outcome) =
            emit_case("too-many-divs", &format!("let a = 100; {} x0", lets.join(" ")), Lang::Tm, None);
        assert_eq!(out, "");
        assert_eq!(
            err,
            "error: the TM backend refuses this program: its register file, call-frame bank, `*` count (over 32) \
             or `/` and `%` count (over 20) is too large\n"
        );
        assert!(matches!(outcome, Outcome::ToolFailed));
    }

    #[test]
    fn a_type_error_is_the_programs_fault() {
        let (out, err, outcome) = emit_case("type-error", "1 + true", Lang::Tm, None);
        assert_eq!(out, "");
        assert_ne!(err, "");
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    /// λ's first producer. The emitted text must re-parse under `parse_lambda`, which is the same
    /// standard `emit --lang tm` meets through `parse_tm_full`.
    #[test]
    fn emitted_lambda_re_parses() {
        let (text, err, outcome) = emit_case("lambda", "1 + 2", Lang::Lambda, None);
        assert!(matches!(outcome, Outcome::Emitted), "stderr: {err}");
        let (term, ds) = redextape_core::lambda::parse_lambda(&text);
        assert!(ds.is_empty(), "emitted lambda must re-parse cleanly, got: {ds:?}");
        assert!(term.is_some());
    }

    /// The rxm target's round trip: what `emit` writes, `parse_rxm` reads — preamble comment and all.
    #[test]
    fn emitted_rxm_parses_back() {
        let (text, err, outcome) = emit_case("rxm", "1 + 2", Lang::Rxm, None);
        assert!(err.is_empty(), "no stderr: {err}");
        assert!(matches!(outcome, Outcome::Emitted), "emit succeeded");
        let (prog, ds) = redextape_core::tm::parse_rxm(&text);
        assert!(ds.is_empty(), "the emitted file parses: {ds:?}");
        assert!(!prog.expect("parses").code.is_empty(), "and it is not empty");
    }

    /// **EVERY VALUE.** A `default_value_t` on the flag would make an explicit `--encoding binary`
    /// indistinguishable from an omitted one, so it would slip through the guard at exit 0, and a
    /// test that passed only `Unary` would miss it.
    #[test]
    fn encoding_is_rejected_off_the_tm_target() {
        for &encoding in MachineKind::ALL {
            let (out, err, outcome) =
                emit_case(&format!("enc-off-target-{encoding:?}"), "1 + 2", Lang::Lambda, Some(encoding));
            assert_eq!(out, "", "{encoding:?} must emit nothing");
            assert!(err.contains("--encoding"), "{encoding:?} got: {err}");
            assert!(matches!(outcome, Outcome::ToolFailed), "{encoding:?} must be ToolFailed");
        }
    }

    /// And omitting it is still fine off `tm`, which is the half the `Option` must not break.
    #[test]
    fn an_omitted_encoding_is_fine_off_the_tm_target() {
        let (out, err, outcome) = emit_case("enc-absent", "1 + 2", Lang::Rxm, None);
        assert!(matches!(outcome, Outcome::Emitted), "stderr: {err}");
        assert_ne!(out, "");
    }

    /// A program whose values do not fit the widest tape field unary has. **THE FILE MUST NOT BE
    /// WRITTEN.** `run_tm_described` still returns `Ok` here — it built a valid header for a run
    /// that started — and emitting it would produce a machine that halts in its `overflow` state, a
    /// file `run` can only refuse.
    #[test]
    fn a_program_that_overflows_the_widest_field_is_refused_not_emitted() {
        let (out, err, outcome) = emit_case("overflow", OVERFLOW_SRC, Lang::Tm, Some(MachineKind::Unary));
        assert_eq!(out, "", "no machine may be written for an overflowing program");
        assert!(err.contains("MAX_FIELD_WIDTH"), "the message must name the ceiling, got: {err}");
        assert!(err.contains("--encoding binary"), "the message must name the alternative, got: {err}");
        assert!(matches!(outcome, Outcome::ToolFailed), "the program is fine; this tool cannot express it");
    }

    /// The other half of that message, and the proof the refusal is about the ENCODING rather than
    /// the program: the same source emits a complete, re-parsable machine under `binary`.
    #[test]
    fn binary_succeeds_where_unary_overflowed() {
        let (text, err, outcome) = emit_case("overflow-binary", OVERFLOW_SRC, Lang::Tm, Some(MachineKind::Binary));
        assert!(matches!(outcome, Outcome::Emitted), "stderr: {err}");
        let doc = redextape_core::tm::parse_tm_full(&text);
        assert!(doc.diagnostics.is_empty(), "got: {:?}", doc.diagnostics);
        assert!(doc.machine.is_some() && doc.header.is_some());
    }

    /// A program whose fitting run hits `TM_DEFAULT_CAPS` without overflowing.
    const CAPPED_SRC: &str =
        "let mut i = 0; let mut s = 0; while i < 30 { let mut j = 0; while j < 30 { s = 1; j = j + 1; } i = i + 1; } s";

    /// A capped fitting run is NOT the overflow case. The header records the initial tapes and the
    /// decoding recipe, never the answer, so the file describes exactly the machine that was built —
    /// it is emitted, exit 0, and stderr says it will meet the same cap when run.
    #[test]
    fn a_capped_fitting_run_still_emits_and_says_so() {
        let (text, err, outcome) = emit_case("hitcap", CAPPED_SRC, Lang::Tm, Some(MachineKind::Unary));
        assert!(matches!(outcome, Outcome::Emitted), "a capped fitting run still emits; stderr: {err}");
        assert!(err.starts_with("note:"), "the note must not read as an error, got: {err}");
        assert!(err.contains("TM_DEFAULT_CAPS"), "the note must name the cap, got: {err}");
        let doc = redextape_core::tm::parse_tm_full(&text);
        assert!(
            doc.diagnostics.is_empty(),
            "the emitted file must still be a valid machine, got: {:?}",
            doc.diagnostics
        );
        assert!(doc.machine.is_some() && doc.header.is_some());
    }

    /// **`emit` DOES NOT RUN A SYMBOLIC MACHINE,** which has no width to fit, so a program that never halts is
    /// written with no note. The file is the machine: it reads back whole.
    #[test]
    fn a_symbolic_machine_that_never_halts_is_written_with_no_note() {
        let (text, err, outcome) =
            emit_case("symbolic-spin", "fn f(x) { f(x) } f(1)", Lang::Tm, Some(MachineKind::Symbolic));
        assert_eq!(err, "");
        assert!(matches!(outcome, Outcome::Emitted));
        let (doc, _) = redextape_core::tm::symbolic::parse_symbolic_nav(&text);
        assert_eq!(doc.diagnostics, [], "{text}");
        assert!(doc.machine.is_some(), "{text}");
    }

    /// A balanced sum of 1,024 reads of one variable. Each read lands in a register of its own, so on one
    /// shared tape the head walks between the variable's cell and one further off each time, a state a cell.
    fn wide_sum() -> String {
        let sum = |a: &String| format!("({a} + {a})");
        format!("let a = 1; {}", std::iter::successors(Some("a".to_owned()), |a| Some(sum(a))).nth(10).unwrap())
    }

    /// **THE ADVICE NAMES THE SETTING THE COUNT CAME FROM, AND IT WORKS:** the same program fits with `auto`,
    /// which gets no advice of its own, since it already builds every tape there is.
    #[test]
    fn a_symbolic_machine_past_the_state_ceiling_is_refused_naming_the_tape_count() {
        let symbolic = Options { encoding: Some(MachineKind::Symbolic), ..Options::default() };
        let one = RegTapes::Count(1);
        let configured = Defaults { reg_tapes: one, ..Defaults::default() };
        for (case, opts, remedy) in [
            ("typed", Options { reg_tapes: Some(one), ..symbolic }, "`--reg-tapes`, or drop it"),
            ("key", Options { defaults: configured, ..symbolic }, "`emit.reg-tapes`, or set it to 0"),
        ] {
            let (out, err, outcome) = emit_opts(&format!("symbolic-too-large-{case}"), &wide_sum(), Lang::Tm, opts);
            assert_eq!(out, "", "{case}");
            let want = format!(
                "error: this program lowers to more than 1000000 TM states\n  fewer register tapes make more \
                 states: raise {remedy}\n"
            );
            assert_eq!(err, want, "{case}");
            assert!(matches!(outcome, Outcome::ToolFailed), "{case}: the program is fine");
        }
        let (_, err, outcome) = emit_opts("symbolic-wide-auto", &wide_sum(), Lang::Tm, symbolic);
        assert!(matches!(outcome, Outcome::Emitted), "{err}");
        for typed in [true, false] {
            let said = symbolic_too_large(RegTapes::Auto, typed);
            assert_eq!(said, "this program lowers to more than 1000000 TM states");
        }
    }

    /// `--reduce` as typed, with nothing else set.
    fn reduce_opts(list: &str) -> Options<'_> {
        Options { reduce: Some(list), ..Options::default() }
    }

    #[test]
    fn reduce_is_rejected_off_the_tm_target() {
        for &lang in Lang::value_variants().iter().filter(|&&lang| lang != Lang::Tm) {
            let (out, err, outcome) =
                emit_opts(&format!("reduce-off-target-{lang:?}"), "1 + 2", lang, reduce_opts("fold"));
            assert_eq!(out, "", "{lang:?}");
            assert_eq!(err, "error: `--reduce` applies to `--lang tm` only\n", "{lang:?}");
            assert!(matches!(outcome, Outcome::ToolFailed), "{lang:?}");
        }
    }

    /// **`StageKind::parse` MATCHES EXACTLY, CASE INCLUDED.** `Fold`, `FOLD` and `single -tape` are not
    /// `is_stage_list`'s `fold, single-tape, two-symbol` under any looser reading of `header.rs`'s
    /// `StageKind::parse` — an exact, case-sensitive `==` against `name()` — so all three are refused
    /// the same as an unknown stage.
    #[test]
    fn a_stage_list_that_is_empty_out_of_order_repeated_or_unknown_is_refused_naming_the_order() {
        for (i, list) in
            ["", "single-tape,fold", "fold,fold", "fold,unfold", "Fold", "FOLD", "single -tape"].into_iter().enumerate()
        {
            let (out, err, outcome) = emit_opts(&format!("reduce-list-{i}"), "1 + 2", Lang::Tm, reduce_opts(list));
            assert_eq!(out, "", "{list:?}");
            let want = format!(
                "error: `--reduce` takes stages from `fold, single-tape, two-symbol`, comma-separated, in that \
                 order and each at most once; got `{list}`\n"
            );
            assert_eq!(err, want, "{list:?}");
            assert!(matches!(outcome, Outcome::ToolFailed), "{list:?}");
        }
    }

    #[test]
    fn a_stage_list_allows_spaces_around_its_commas() {
        let all = vec![StageKind::Fold, StageKind::SingleTape, StageKind::TwoSymbol];
        assert_eq!(stage_list(" fold , single-tape,two-symbol "), Ok(all));
    }

    /// A reduction is checked against the value the fitting run computed, so a capped fitting run, which
    /// `emit` writes without `--reduce`, writes nothing with it.
    ///
    /// The run's outcome is set to `HitCap` by hand: a program that really reaches `TM_DEFAULT_CAPS` takes
    /// over a second in a debug build, and `emit_reduced` reads nothing of the run but its outcome here.
    #[test]
    fn a_capped_fitting_run_is_not_reduced() {
        let (program, _) = redextape_core::parser::parse("1 + 2");
        let core = redextape_core::desugar::desugar(&program.unwrap());
        let mut d = redextape_core::tm::run_tm_described(
            &core,
            EncodingKind::Unary,
            redextape_core::ty::Ty::Nat,
            redextape_core::tm::TM_DEFAULT_CAPS,
        )
        .unwrap();
        d.run = redextape_core::tm::TmRun::HitCap;
        let mut err = Vec::new();
        let written =
            emit_reduced(&d, &[StageKind::Fold], EncodingKind::Unary, Width::AutoFit, false, &mut err).unwrap();
        let err = String::from_utf8(err).unwrap();
        assert_eq!(written, None, "no file");
        assert!(err.starts_with("error: no reduced machine was written: the fitting run did not halt"), "{err}");
    }

    /// **A `ReduceError` IS AN ERROR, AND NO FILE IS WRITTEN.** Every other `--reduce` failure test
    /// above runs with `dest: None`, so their "no file" check observes only empty stdout, which a
    /// failure produces either way. This is the deepest failure a real compiled program reaches under
    /// `--reduce`: past every argument check (unlike `reduce_is_rejected_off_the_tm_target` and the
    /// stage-list test above, both refused before the input is even read), through parsing,
    /// type-checking, desugaring and the actual fitting TM run, which is where this source's
    /// `Overflow` comes from. A genuine `ReduceError::Refused` / `Layout` / `Unverified` needs a
    /// hand-built `Machine` to trigger for real — `reduced_file.rs`'s own tests reach for
    /// `run_of`/`walk`/`bank` fixtures for exactly that reason — so this program is the closest a real
    /// `.rxt` source gets to the producer.
    #[test]
    fn an_overflowing_program_is_refused_under_reduce_as_it_is_without() {
        let encoding = Some(MachineKind::Unary);
        let reduced = Options { encoding, ..reduce_opts("fold") };
        let (out, err, outcome) = emit_opts("reduce-overflow", OVERFLOW_SRC, Lang::Tm, reduced);
        let (_, plain, _) = emit_case("reduce-overflow-plain", OVERFLOW_SRC, Lang::Tm, encoding);
        assert_eq!(out, "");
        assert_eq!(err, plain, "the same refusal, word for word");
        assert!(matches!(outcome, Outcome::ToolFailed));

        // No file is written when none was there.
        let dir = redextape_test_support::ScratchDir::new("reduce-overflow-dest").unwrap();
        let dest = dir.join("out.tm");
        let (err, outcome) = emit_opts_to("reduce-overflow-dest", OVERFLOW_SRC, Lang::Tm, reduced, &dest);
        assert_eq!(err, plain, "the same refusal with a real output path given");
        assert!(matches!(outcome, Outcome::ToolFailed));
        assert!(!dest.exists(), "a ReduceError must write no file, but one exists at {}", dest.display());

        // A file already there is left exactly as it was — not deleted, and not overwritten.
        std::fs::write(&dest, "sentinel\n").unwrap();
        let (err, outcome) = emit_opts_to("reduce-overflow-dest-2", OVERFLOW_SRC, Lang::Tm, reduced, &dest);
        assert_eq!(err, plain, "the same refusal again, with a file already at the destination");
        assert!(matches!(outcome, Outcome::ToolFailed));
        assert_eq!(
            std::fs::read_to_string(&dest).unwrap(),
            "sentinel\n",
            "a file already at the destination must be left untouched"
        );
    }

    /// Every one of core's five refusal names gets its own cause, and only `too-many-states` may blame
    /// the state ceiling. Each of the five cases below asserts its own explanation's substance, not only
    /// that a name appears, and the final loop over all five re-confirms that `MAX_MACHINE_STATES` shows
    /// up in exactly one message.
    ///
    /// The block after it pins the same property for `Unverified`, which is one variant over four causes.
    #[test]
    fn every_reduce_refusal_names_its_cause() {
        use redextape_core::tm::reduction::{
            ALPHABET_COLLISION, CODE_DOES_NOT_COVER_ALPHABET, LEFT_END_COLLISION, TOO_MANY_STATES, TOO_MANY_TAPES,
        };
        for (e, cause) in [
            (ReduceError::LayoutCollision('a'), "the symbol `a`"),
            (ReduceError::Layout, "cannot be laid out"),
            (ReduceError::Unverified, "within 1000000000 steps"),
            (ReduceError::StageList, "not `fold, single-tape, two-symbol` in order"),
            (ReduceError::NotRan, "did not finish"),
        ] {
            let said = reduce_refusal(&e);
            assert!(said.contains(cause), "{e:?}: {said}");
        }
        for (name, explains) in [
            (TOO_MANY_STATES, "MAX_MACHINE_STATES"),
            (TOO_MANY_TAPES, "MAX_ENCODABLE_TAPES"),
            (ALPHABET_COLLISION, "reserves for its own markers"),
            (CODE_DOES_NOT_COVER_ALPHABET, "no pattern for one of the symbols"),
            (LEFT_END_COLLISION, "plants at the tape's left end"),
        ] {
            let said = reduce_refusal(&ReduceError::Refused(name));
            assert!(said.contains(&format!("with `{name}`")), "{name}: {said}");
            assert!(said.contains(explains), "{name} must carry its own explanation: {said}");
            assert_eq!(
                said.contains("MAX_MACHINE_STATES"),
                name == TOO_MANY_STATES,
                "only `too-many-states` may blame the state ceiling: {said}"
            );
        }

        // `Unverified` is the same defect one variant further along: `reduce_within` raises it from FOUR
        // places and the variant cannot say which, so the message has to name all four. The misses are
        // collected rather than asserted one at a time, so a run reports every cause that went missing
        // instead of stopping at the first.
        let said = reduce_refusal(&ReduceError::Unverified);
        let missing: Vec<&str> = [
            "measures its skeleton from did not halt",
            "took no step",
            "stopped outside an accept state",
            "did not decode to the program's value",
        ]
        .into_iter()
        .filter(|cause| !said.contains(cause))
        .collect();
        assert!(missing.is_empty(), "`Unverified` must name all four causes; missing {missing:?}:\n  {said}");
    }

    /// `emit --lang rxm` writes a header when `RxmHeader::for_type` can name the common path's `ty`
    /// (already computed before `match lang`). A distinct case name from `emitted_rxm_parses_back`'s
    /// `"rxm"` — `emit_case` keys a temp directory by case, and reusing one is a race two tests should
    /// not share even though, here, they would have written identical bytes.
    #[test]
    fn emitted_rxm_carries_a_result_header() {
        let (text, err, outcome) = emit_case("rxm-header", "1 + 2", Lang::Rxm, None);
        assert!(err.is_empty(), "no stderr: {err}");
        assert!(matches!(outcome, Outcome::Emitted));
        assert!(text.contains("result Int"), "the header names the result type:\n{text}");
        let doc = redextape_core::tm::parse_rxm_full(&text);
        let (prog, header, ds) = (doc.program, doc.header, doc.diagnostics);
        assert!(ds.is_empty(), "the emitted file parses: {ds:?}");
        assert_eq!(header.map(|h| h.result), Some(redextape_core::ty::Ty::Int));
        assert_ne!(prog.expect("parses").code, [] as [redextape_core::tm::Instr; 0]);
    }

    /// **A FREE TYPE VARIABLE IS WRITTEN AS `Nat`.** `[]` is never constrained by anything else in the
    /// program, so its element type stays a variable, `List<t1>`, which `parse_ty` refuses. A closed
    /// `List<t>` holds no `t`, so reading it as `List<Nat>` reads the same value. `[[]]` nests the variable
    /// a level deeper. Each file starts with its header and runs to the program's value.
    ///
    /// Not a function-typed fixture: a type holding a function is headered as `ty::show` writes it,
    /// which `a_function_typed_result_is_emitted_as_rxm_with_its_type` pins.
    #[test]
    fn a_polymorphic_result_type_is_headered_with_nat() {
        for (case, src, header, value) in [
            ("rxm-var", "[]", "result List<Nat>\n", "[]"),
            ("rxm-var-nested", "[[]]", "result List<List<Nat>>\n", "[[]]"),
        ] {
            let (text, err, outcome) = emit_case(case, src, Lang::Rxm, None);
            assert!(matches!(outcome, Outcome::Emitted), "{src}: {err}");
            let listing = text.strip_prefix(RXM_PREAMBLE).expect("the preamble comes first");
            assert!(listing.starts_with(header), "{src}: the header names the type, `Nat` for its variable:\n{text}");
            let doc = redextape_core::tm::parse_rxm_full(&text);
            assert!(doc.diagnostics.is_empty(), "{src}: {:?}", doc.diagnostics);
            let (prog, header) = (doc.program.expect("parses"), doc.header.expect("headered"));
            let redextape_core::tm::RxmRun::Ran(outcome) =
                redextape_core::tm::run_rxm(&prog, redextape_core::tm::rxm::DEFAULT_CAPS)
            else {
                panic!("{src}: the emitted file halts")
            };
            let got = redextape_core::tm::decode_rxm_ty_reason(&outcome, &header.result).expect("decodes");
            assert_eq!(
                redextape_core::value::format_value_capped(&got, &header.result, usize::MAX).unwrap(),
                value,
                "{src}"
            );
        }
    }

    /// **A FUNCTION-TYPED RESULT IS EMITTED, AS `--lang tm` EMITS IT.** `RxmHeader::for_type` names the
    /// grounded type (`|x| x` is `(t1) -> t1` raw), the listing re-parses with that header, and tm's
    /// header names the same type, so `run` decodes either file's result by one type.
    #[test]
    fn a_function_typed_result_is_emitted_as_rxm_with_its_type() {
        for (src, header, elem) in [
            ("|x| x + 1", "result (Int) -> Int\n", redextape_core::ty::Ty::Int),
            ("|x| x", "result (Nat) -> Nat\n", redextape_core::ty::Ty::Nat),
        ] {
            let fun = redextape_core::ty::Ty::Fun(vec![elem.clone()], Box::new(elem));
            let (text, err, outcome) = emit_case("rxm-fun", src, Lang::Rxm, None);
            assert!(matches!(outcome, Outcome::Emitted), "{src}: {err}");
            let listing = text.strip_prefix(RXM_PREAMBLE).expect("the preamble comes first");
            assert!(listing.starts_with(header), "{src}: the header names the type:\n{text}");
            let doc = redextape_core::tm::parse_rxm_full(&text);
            assert!(doc.diagnostics.is_empty(), "{src}: {:?}", doc.diagnostics);
            assert_eq!(doc.header.map(|h| h.result), Some(fun.clone()), "{src}");
            let (tm, _, _) = emit_case("rxm-fun-tm", src, Lang::Tm, None);
            let tm_header = redextape_core::tm::parse_tm_full(&tm).header.map(|h| h.result);
            assert_eq!(tm_header, Some(fun), "{src}: tm's header names the same type");
        }
    }

    /// **A LIST NESTED PAST `MAX_TY_DEPTH` IS REFUSED FOR ITS DEPTH.** The encodings cover it; only the
    /// `result` line cannot name it, so the message names the limit. A function at the bottom of as deep a
    /// list is refused for the same reason, one level deeper, as `ty::depth` counts a function type.
    #[test]
    fn a_list_nested_past_the_depth_limit_is_refused_for_its_depth() {
        let max = redextape_core::ty::MAX_TY_DEPTH;
        let depth = max + 2;
        let nested = |inner: &str| format!("{}{inner}{}", "[".repeat(depth), "]".repeat(depth));
        let ty = format!("{}Int{}", "List<".repeat(depth), ">".repeat(depth));
        let symbolic = Some(MachineKind::Symbolic);
        for (lang, encoding, file) in
            [(Lang::Rxm, None, "an rxm file's"), (Lang::Tm, None, "a TM file's"), (Lang::Tm, symbolic, "a TM file's")]
        {
            let (out, err, outcome) = emit_case("deep-list", &nested("1"), lang, encoding);
            assert_eq!(out, "", "{lang:?}: nothing may be written");
            assert_eq!(
                err,
                format!(
                    "error: `--lang {}` cannot emit a result of type `{ty}`\n  {file} `result` line must name \
                     a type `run` can decode, which nests types at most {max} deep; this type nests them {depth} deep\n",
                    if lang == Lang::Rxm { "rxm" } else { "tm" }
                ),
                "{lang:?}"
            );
            assert!(matches!(outcome, Outcome::ToolFailed), "{lang:?}");
            let (out, err, _) = emit_case("deep-fun", &nested("|x| x + 1"), lang, encoding);
            assert_eq!(out, "", "{lang:?}: nothing may be written for a deep list of functions either");
            let fun_depth = format!("this type nests them {} deep\n", depth + 1);
            assert!(err.ends_with(&fun_depth), "{lang:?}: a function under the spine is one level more: {err}");
        }
        let dir = redextape_test_support::ScratchDir::new("emit-deep-exe").unwrap();
        let (err, outcome) =
            emit_opts_to("deep-list-exe", &nested("1"), Lang::Exe, Options::default(), &dir.join("prog"));
        assert_eq!(
            err,
            format!(
                "error: `--lang exe` cannot emit a result of type `{ty}`\n  an executable's runtime takes a result \
                 type that nests types at most {max} deep; this type nests them {depth} deep\n"
            )
        );
        assert!(matches!(outcome, Outcome::ToolFailed));
        assert!(!dir.join("prog").exists(), "nothing may be written");
        for lang in [Lang::Clif, Lang::Llvm, Lang::Asm] {
            let (out, err, outcome) = emit_case("deep-list-native", &nested("1"), lang, None);
            assert_eq!((out.is_empty(), err.as_str()), (false, ""), "{lang:?}: a native form names no type");
            assert!(matches!(outcome, Outcome::Emitted), "{lang:?}");
        }
    }

    #[test]
    fn an_executable_is_refused_in_the_native_forms_words_when_there_is_no_native_code() {
        let dir = redextape_test_support::ScratchDir::new("emit-no-native-exe").unwrap();
        let (err, outcome) = emit_opts_to("no-native-exe", "head", Lang::Exe, Options::default(), &dir.join("prog"));
        assert_eq!(err, "error: could not make native code for this program: builtin `head` used as a value\n");
        assert_eq!(err, emit_case("no-native-clif", "head", Lang::Clif, None).1);
        assert!(matches!(outcome, Outcome::ToolFailed));
        assert!(!dir.join("prog").exists(), "nothing may be written");
    }

    /// **COMPILED OUTPUT IS REFUSED FOR WHAT IT IS, IN EITHER CASE AND FOR EVERY TARGET.** Read as
    /// `.rxt`, each file `emit` writes for `1 + 2` raises parse errors at exit 1, which blames a valid
    /// file on the program. A missing `.tm` gets the same refusal, which is what shows the check comes
    /// before the read.
    #[test]
    fn a_compiled_file_is_refused_before_it_is_parsed() {
        let emitted = |lang| emit_case(&format!("compiled-src-{lang:?}"), "1 + 2", lang, None).0;
        let (tm, rxm, lambda) = (emitted(Lang::Tm), emitted(Lang::Rxm), emitted(Lang::Lambda));
        let (clif, llvm, asm) = (emitted(Lang::Clif), emitted(Lang::Llvm), emitted(Lang::Asm));
        let cases = [
            ("m.tm", tm.as_str(), "a Turing machine"),
            ("M.TM", tm.as_str(), "a Turing machine"),
            ("r.rxm", rxm.as_str(), "a register-machine program"),
            ("R.RXM", rxm.as_str(), "a register-machine program"),
            ("q.rxlambda", lambda.as_str(), "a λ term"),
            ("Q.RxLambda", lambda.as_str(), "a λ term"),
            ("p.clif", clif.as_str(), "a clif listing"),
            ("p.ll", llvm.as_str(), "an LLVM IR listing"),
            ("P.S", asm.as_str(), "an assembly listing"),
        ];
        let dir = redextape_test_support::ScratchDir::new("emit-compiled").unwrap();
        for (filename, src, noun) in cases {
            let p = dir.join(filename);
            std::fs::write(&p, src).unwrap();
            for &lang in Lang::value_variants() {
                let (mut out, mut err) = (Vec::new(), Vec::new());
                let outcome =
                    run(&Input::from_arg(&p), lang, Options::default(), None, &mut out, &mut err, false).unwrap();
                let err = String::from_utf8(err).unwrap();
                assert!(out.is_empty(), "{filename} {lang:?}");
                assert!(
                    err.contains(&format!("is already {noun}, which `emit` does not take")),
                    "{filename} {lang:?}: {err}"
                );
                assert!(!err.contains("Error"), "{filename} {lang:?} was parsed as a program: {err}");
                assert!(matches!(outcome, Outcome::ToolFailed), "{filename} {lang:?}: the tool cannot answer, exit 2");
            }
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let missing = dir.join("nope.tm");
        let outcome =
            run(&Input::from_arg(&missing), Lang::Tm, Options::default(), None, &mut out, &mut err, false).unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("is already a Turing machine"), "refused before the read: {err}");
        assert!(matches!(outcome, Outcome::ToolFailed));
    }
}
