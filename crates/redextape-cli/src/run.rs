//! `redextape run` — execute a program and print its value.
//!
//! **THE EXIT-CODE RULE IS "WHOSE FAULT IS IT".** `Outcome::ProgramFailed` (exit 1) means the input
//! is at fault: it did not parse, did not typecheck, or ran and faulted. `Outcome::ToolFailed`
//! (exit 2) means this tool could not answer a question about a program that may be perfectly good — a
//! backend that cannot lower it, a number too wide for the machine's tape field, a value past a limit on
//! decoding or printing it, or an unreadable file. Collapsing the two would tell a script the program failed
//! when it did not.

use crate::form::{Form, WriteOnly, source_language};
use crate::input::Input;
use crate::machine::{
    DEFAULT_ENCODING, SYMBOLIC_HAS_NO_FIELD, no_lambda_lowering, no_tm_lowering, reg_tapes_off_encoding,
    symbolic_too_large, tm_too_large, write_curried_hint,
};
use crate::native::{NativeRequest, run_native_backend};
use crate::opt::OptRequest;
use crate::report;
use redextape_core::language::{Language, Options};
use redextape_core::tm::symbolic::{RegTapes, SIGNED_OVERFLOW, SymbolicDocument};
use redextape_core::tm::{EncodingKind, MachineKind, OptConfig, TmDocument, TmFile};

/// Which evaluator runs a `.rxt`, `.rxc` or `.rxml` program. A `.tm` or `.rxm` file is already compiled and takes
/// none of these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Backend {
    /// The tree-walking interpreter, and the only backend that takes every program that typechecks. It
    /// has limits of its own on steps and depth, so another backend can finish a program that this one
    /// does not. A function prints as `<fn>`, or as `<fun>` in rxML.
    #[default]
    Reference,
    /// Lower to the λ-calculus, reduce, and decode the normal form back to a value. The decode is
    /// directed by the program's type and covers Nat, Int, Bool, Unit, Char, String, `List<T>`, tuples and
    /// declared types; a result that holds a function prints its normal form as λ text instead, since a
    /// function is a value there, unless its type names a declared type outside any function type: then
    /// it prints as it does under `reference`, or is refused if a limit stops the decode.
    Lambda,
    /// Lower to a Turing machine, simulate it, and decode the final tapes. The decode is directed by
    /// the program's type: a tape encodes Nat, Int, Bool, Unit, Char, String, `List<T>`, tuples and declared
    /// types, and a function prints as it does under `reference`.
    Tm,
    /// Compile to machine code and run it in this process. The decode is directed by the program's type, as
    /// `tm`'s is, and a function prints as it does under `reference`. Calls can nest far deeper here than
    /// under `reference`. Only the turns of loops count as steps, so a program that makes a great many calls
    /// that return can run for as long as they take.
    Native,
}

/// What happened, in exactly the three shapes `main` maps to exit codes.
pub enum Outcome {
    /// Ran and printed a value.
    Ran,
    /// The input is at fault — did not parse, did not typecheck, or faulted while running.
    ProgramFailed,
    /// This tool could not answer. The program may be perfectly good.
    ToolFailed,
}

/// The machine `Backend::Tm` was asked to build, as the flags were typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MachineRequest {
    /// `--encoding`, or `None` when it was not passed, for `DEFAULT_ENCODING`: `emit.encoding` is `emit`'s alone.
    pub encoding: Option<MachineKind>,
    /// `--reg-tapes`, or `None` when it was not passed, for `RegTapes::Auto`.
    pub reg_tapes: Option<RegTapes>,
}

impl MachineRequest {
    fn kind(self) -> MachineKind {
        self.encoding.unwrap_or(DEFAULT_ENCODING)
    }
}

/// Run `input` on `backend` and print the value to `out`. `None` is an omitted `--backend`, which
/// runs a program on `Backend::Reference`; any `Some` on a `.tm` or `.rxm` file is refused.
/// `opt` is the rxm optimization `Backend::Tm` and `Backend::Native` run with, `machine` the machine the first
/// builds and `native` the code the second makes. A flag that asked for any of them is refused with a backend that
/// does not take it and on a `.tm` or `.rxm` file.
///
/// # Errors
///
/// Only `io::Error` from writing to `out`/`err`. Every failure of the program or of this tool is an
/// `Outcome`, not an `Err` — an unreadable file is `ToolFailed` with a message, not a propagated
/// error, so `main` has one place that decides exit codes.
#[allow(clippy::too_many_arguments, reason = "one per thing the command line sets, and its three streams")]
pub fn run(
    input: &Input,
    backend: Option<Backend>,
    opt: OptRequest,
    machine: MachineRequest,
    native: NativeRequest,
    options: Options,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    // Before the read, so the answer does not depend on the file's content: a λ term or a listing of native
    // code is refused for what it is, not for the errors it would raise as a program.
    if let Input::Path(p) = input
        && let Some(written) = WriteOnly::from_extension(p)
    {
        let noun = written.noun();
        writeln!(err, "error: `{}` is {noun}, which `run` does not take", input.label())?;
        match written {
            WriteOnly::Lambda => writeln!(
                err,
                "  a bare λ term carries no result type, and the λ backend decodes its result by type, so \
                 there is nothing to decode it against\n  \
                 run the program it was emitted from with `--backend lambda` instead"
            )?,
            WriteOnly::Clif | WriteOnly::Llvm | WriteOnly::Asm => writeln!(
                err,
                "  `redextape` has no reader for {noun}\n  \
                 run the program it was compiled from with `--backend native` instead"
            )?,
        }
        return Ok(Outcome::ToolFailed);
    }
    let src = match input.read() {
        Ok(s) => s,
        Err(e) => {
            writeln!(err, "{e}")?;
            return Ok(Outcome::ToolFailed);
        }
    };
    let label = input.label();
    // ASCII-case-insensitive, because `M.TM` is a real artifact and a byte-for-byte `e == "tm"` would
    // send it down the `.rxt` path, where the lexer produces a cascade of errors and exit 1 blames a
    // perfectly valid file on the program. The table lives in `Form::from_extension`, which is
    // the one copy `fmt` reads too.
    //
    // **A `Form`, not an `Option<Form>`, and that is what lets `is_artifact` answer the next
    // question.** Folding `None` into `Rxt` here — the same fallback `Form::resolve` applies — means
    // "is this already-compiled output" is asked in the one spelling `fmt` also uses, rather than a
    // second time as `Option::is_some` on `from_extension`'s result: two independently-written
    // spellings that agreed only while `from_extension` happened never to return `Rxt`. Both matches
    // below are then total over `Form` with no `_` arm, so a fourth text form breaks this function
    // at compile time.
    //
    // Stdin carries no extension, so `run` treats it as the source language and does not inspect its
    // content. That is a deliberate choice rather than an unimplemented one: executing a program
    // guessed from its content is a different risk from formatting one, and the two commands are
    // allowed to differ here — which is why this reads `from_extension` with a fallback rather than
    // `Form::resolve`, whose stdin arm sniffs.
    let form = match input {
        Input::Path(p) => Form::from_extension(p).unwrap_or(Form::Rxt),
        Input::Stdin => Form::Rxt,
    };
    // Which syntax an `Rxt` input is written in; `.tm` and `.rxm` are not source and ignore it.
    let language = source_language(input);
    if form.is_artifact() && backend.is_some() {
        let noun = match form {
            Form::Tm => "a `.tm` file, which is already a machine",
            Form::Rxm => "a `.rxm` file, which is already a program",
            // The `is_artifact()` guard immediately above is false for `Rxt`, which is the same
            // adjacency `fmt.rs`'s `--width` refusal relies on. Named rather than `_` so a fourth
            // form has to be dispositioned here.
            Form::Rxt => unreachable!("is_artifact() is false for Rxt"),
        };
        writeln!(err, "error: `--backend` does not apply to {noun}")?;
        return Ok(Outcome::ToolFailed);
    }
    let encoding = machine.encoding.map(|_| "--encoding");
    let reg_tapes = machine.reg_tapes.map(|_| "--reg-tapes");
    let codegen = native.codegen.map(|_| "--codegen");
    let cranelift_opt = native.cranelift_opt.map(|_| "--cranelift-opt");
    // The flags by what takes them, in the order a refusal names them.
    let typed = [
        (opt.first_flag, "applies to `--backend tm` and `--backend native` only"),
        (encoding.or(reg_tapes), "applies to `--backend tm` only"),
        (codegen.or(cranelift_opt), "applies to `--backend native` only"),
    ];
    // Which of `typed` this input and backend take, and what to say of the rest when it is not the backend's doing.
    let (taken, artifact) = match (form, backend.unwrap_or_default()) {
        (Form::Tm, _) => ([false; 3], Some("does not apply to a `.tm` file, which is already a machine")),
        (Form::Rxm, _) => ([false; 3], Some("does not apply to a `.rxm` file, which is already a program")),
        (Form::Rxt, Backend::Reference | Backend::Lambda) => ([false; 3], None),
        (Form::Rxt, Backend::Tm) => ([true, true, false], None),
        (Form::Rxt, Backend::Native) => ([true, false, true], None),
    };
    for ((flag, applies_to), taken) in typed.into_iter().zip(taken) {
        if let Some(flag) = flag
            && !taken
        {
            writeln!(err, "error: `{flag}` {}", artifact.unwrap_or(applies_to))?;
            return Ok(Outcome::ToolFailed);
        }
    }
    if let Some(refusal) = reg_tapes_off_encoding(machine.kind(), machine.reg_tapes) {
        writeln!(err, "{refusal}")?;
        return Ok(Outcome::ToolFailed);
    }
    match form {
        Form::Tm => run_artifact_text(&src, &label, out, err, color),
        Form::Rxm => run_rxm_artifact(&src, &label, out, err, color),
        Form::Rxt => match backend.unwrap_or_default() {
            Backend::Reference => run_reference(language, options, &src, &label, out, err, color),
            Backend::Lambda => run_lambda_backend(language, options, &src, &label, out, err, color),
            Backend::Tm => run_tm_backend(language, options, opt.config, machine, &src, &label, out, err, color),
            Backend::Native => run_native_backend(language, options, opt, native, &src, &label, out, err, color),
        },
    }
}

/// Run a `.tm` file of either form.
fn run_artifact_text(
    src: &str,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let file = redextape_core::tm::parse_tm_file(src);
    if !file.diagnostics().is_empty() {
        report::render(err, label, src, file.diagnostics(), color)?;
        return Ok(Outcome::ProgramFailed);
    }
    match file {
        TmFile::Char(doc) => run_char_file(doc, label, out, err),
        TmFile::Symbolic(doc) => run_symbolic_file(doc, label, out, err),
    }
}

/// Simulate a char machine's file. **The header is what makes this possible**: `TmHeader::init` builds the
/// initial tapes and the header's `result` type is what `decode_reduced` decodes against, so a
/// header-less file cannot be run even though it parses perfectly.
///
/// **A REDUCED FILE, `version 2`, RUNS UNDER THE STEPS ITS OWN HEADER RECORDS**, with
/// `TM_DEFAULT_CAPS`'s cell cap, because a reduced machine takes far more steps than that cap's
/// step count allows. It must halt in an accept state, since a reduction's run ends in one, and
/// `decode_reduced` undoes its stages before the value is decoded. A `version 1` file has no
/// reduction to undo: `decode_reduced` decodes a header with no reduction exactly as
/// `decode_tape_ty_file_reason` does, which reads a function result as `<fn>`.
///
/// **THOSE CHECKS ARE `run_caps` AND `value_of_run`, NOT CODE IN THIS FUNCTION.** They sit in core's `tm`
/// module with the `TmHeader` they read, where core's own tests hold each `RunFailure` to its cause; what
/// stays here is only the wording of each for a terminal.
fn run_char_file(
    doc: TmDocument,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    let Some(machine) = doc.machine else {
        writeln!(err, "error: `{label}` carries no machine")?;
        return Ok(Outcome::ProgramFailed);
    };
    let Some(header) = doc.header else {
        writeln!(
            err,
            "error: `{label}` has no header\n  \
             a `.tm` file without one records the transition function and the start state but not \
             the initial tapes, so there is nothing to run\n  \
             re-emit it with `redextape emit --lang tm`, which always writes a header"
        )?;
        return Ok(Outcome::ToolFailed);
    };
    let init = header.init(machine.tapes);
    let defaults = redextape_core::tm::TM_DEFAULT_CAPS;
    let caps = redextape_core::tm::run_caps(&header);
    let (tapes, state, status, _steps) = redextape_core::tm::simulate_final(&machine, &init, caps);
    let decoded = match redextape_core::tm::value_of_run(&machine, &header, &tapes, state, status) {
        Err(redextape_core::tm::RunFailure::HitCap) => {
            match &header.reduction {
                None => writeln!(err, "error: {}", default_caps_met())?,
                Some(r) => writeln!(
                    err,
                    "error: the reduced machine did not halt within the {} steps its header records, or {} tape cells",
                    r.steps, defaults.cells
                )?,
            }
            return Ok(Outcome::ProgramFailed);
        }
        Err(redextape_core::tm::RunFailure::NotAccept(halted_in)) => {
            writeln!(
                err,
                "error: `{label}`'s reduced machine halted in `{}`, which is not an accept state\n  \
                 a reduction's run ends in an accept state, so these tapes hold no value",
                machine.states[halted_in as usize].name
            )?;
            return Ok(Outcome::ProgramFailed);
        }
        // Exit 2, as `emit` gives the same overflow: the machine ran faithfully, and its field may only have been
        // too narrow, so the tool has no answer and cannot blame the file for it.
        Err(redextape_core::tm::RunFailure::Overflow) => {
            writeln!(
                err,
                "error: `{label}`'s machine halted in its `overflow` state: {} outgrew the {}-cell tape \
                 field its header records\n  \
                 the tapes hold truncated fields, so there is no value to print\n  \
                 re-emit it with `redextape emit --lang tm`, which widens the field until everything fits \
                 or writes no file",
                redextape_core::tm::OVERFLOWING_NUMBER,
                header.width
            )?;
            return Ok(Outcome::ToolFailed);
        }
        Err(redextape_core::tm::RunFailure::Decode(failure)) => Err(failure),
        Ok(v) => Ok(v),
    };
    // **TWO CAUSES REACH THIS DECODE, WITH OPPOSITE FAULT ATTRIBUTIONS — SEE `DecodeFailure`.**
    // The parser has already refused a `result` type it cannot read, but a decode has limits of its own
    // (`DecodeFailure::BudgetExhausted` lists them), and a completely TRUTHFUL header can still pass one. So
    // there are two causes, not one: `DecodeFailure::Mismatch` — the tapes disagree with the type the file
    // itself declares — is the file's fault, exit 1. `DecodeFailure::BudgetExhausted` is this tool's limit on
    // an otherwise-good file, exit 2 — the SAME distinction `run_rxm_artifact` draws for the identical two
    // causes on the `.rxm` form.
    report_tm_decode(decoded, label, &header.result, out, err)
}

/// The second line of a refusal at a limit on `doing`, "Printing" or "Decoding" a value. The printer and the machines'
/// decoders each report every limit alike, so the line names them all. `whose` names what is not at fault.
pub(crate) fn limits(doing: &str, whose: &str) -> String {
    format!(
        "{doing} limits how large and how deep a result and its types can get; the value may be entirely valid — this \
         is the tool's limit, not the {whose}'s"
    )
}

/// The end of a refusal to `verb`, "print" or "decode", a value past a limit, after what produced the value: the rest
/// of the first line, and `limits`.
fn past_limits(verb: &str, doing: &str, whose: &str) -> String {
    format!("but it or its type is too large or too deep to {verb}\n  {}", limits(doing, whose))
}

/// The end of a refusal to print a decoded value, after what decoded it. The decoders hold the printer's limits on
/// depth and types too, so only the size of a value that decoded can stop its print.
fn too_large_to_print(whose: &str) -> String {
    format!(
        "but it is too large to print\n  Printing limits how large a result can get; the value may be entirely valid — \
         this is the tool's limit, not the {whose}'s"
    )
}

/// Simulate a symbolic machine's file. Its header says how each tape starts and names the type of the answer, so
/// every such file can run. The run has `TM_DEFAULT_CAPS`, as a char machine's file that is no reduction has.
///
/// What `run_char_file` says of `value_of_run` holds here for `symbolic::value_of_run`: core decides whether there
/// is an answer, and this words why there is none.
fn run_symbolic_file(
    doc: SymbolicDocument,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    use redextape_core::tm::{DecodeFailure, RunFailure, symbolic};
    let (Some(machine), Some(result)) = (doc.machine, doc.result) else {
        writeln!(err, "error: `{label}` carries no machine")?;
        return Ok(Outcome::ProgramFailed);
    };
    let end = symbolic::simulate(&machine, redextape_core::tm::TM_DEFAULT_CAPS, &mut |_| {});
    let decoded = match symbolic::value_of_run(&machine, &result, &end) {
        Err(RunFailure::HitCap) => {
            writeln!(err, "error: {}", default_caps_met())?;
            return Ok(Outcome::ProgramFailed);
        }
        // Exit 1, where the same halt of a char machine exits 2: no field was too narrow here, so the signed
        // arithmetic is at fault.
        Err(RunFailure::Overflow) => {
            writeln!(err, "error: `{label}`'s machine halted in its `overflow` state: {SIGNED_OVERFLOW}")?;
            return Ok(Outcome::ProgramFailed);
        }
        Err(RunFailure::Decode(failure)) => Err(failure),
        // `symbolic::value_of_run` never gives this one, which is a reduction's. It too would mean that the tapes
        // hold no value.
        Err(RunFailure::NotAccept(_)) => Err(DecodeFailure::Mismatch),
        Ok(v) => Ok(v),
    };
    report_tm_decode(decoded, label, &result, out, err)
}

/// What stopped a machine that met `TM_DEFAULT_CAPS`, after `error: `.
fn default_caps_met() -> String {
    let caps = redextape_core::tm::TM_DEFAULT_CAPS;
    format!("the machine did not halt within {} steps or {} tape cells (`TM_DEFAULT_CAPS`)", caps.steps, caps.cells)
}

/// The two file runners' final `match`, on the two `DecodeFailure` causes — extracted so the MAPPING
/// (which message, which `Outcome`) can be pinned directly, without paying for a decode that actually
/// runs out of nodes. See `an_rxm_artifact_that_exhausts_the_decode_budget_is_the_tools_limit`'s
/// doc (the `.rxm` sibling test) for what that would cost and why this seam exists instead.
fn report_tm_decode(
    result: Result<redextape_core::value::Value, redextape_core::tm::DecodeFailure>,
    label: &str,
    result_ty: &redextape_core::ty::Ty,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    match result {
        Ok(v) => {
            if let Some(text) =
                redextape_core::value::format_value_capped(&v, result_ty, redextape_core::value::MAX_PRINT_NODES)
            {
                writeln!(out, "{text}")?;
                Ok(Outcome::Ran)
            } else {
                writeln!(err, "error: `{label}`'s tapes decoded to a value, {}", too_large_to_print("file"))?;
                Ok(Outcome::ToolFailed)
            }
        }
        Err(redextape_core::tm::DecodeFailure::Mismatch) => {
            writeln!(
                err,
                "error: `{label}`'s tapes do not decode as `{}`\n  \
                 the file is inconsistent: its header declares that result type and its tapes do not hold one",
                redextape_core::ty::show(result_ty)
            )?;
            Ok(Outcome::ProgramFailed)
        }
        Err(redextape_core::tm::DecodeFailure::BudgetExhausted) => {
            writeln!(err, "error: `{label}`'s tapes hold a result, {}", past_limits("decode", "Decoding", "file"))?;
            Ok(Outcome::ToolFailed)
        }
    }
}

/// Run a `.rxm` artifact: parse, validate, require a header, execute, decode.
///
/// **The header check precedes the run, and the ordering is the interesting part.** A header-less
/// `.tm` has nothing to RUN — its header carries the initial tapes — so refusing early is forced
/// there. A header-less `.rxm` is fully runnable; what it lacks is a way to NAME its answer. Running
/// first would spend up to `DEFAULT_CAPS.steps` reaching a value this function must then decline to
/// print, so the check moves ahead of the work it would waste.
///
/// **On the parallel with `run_artifact_text` and `run_char_file`, which is deliberate and not shared.** The
/// two forms run in the same shape — parse, reject diagnostics, unwrap, require a header, execute, decode — and
/// about ten lines of that preamble read alike. They are NOT factored together: `parse_tm_file` and
/// `parse_rxm_full` return different types, `simulate_final` and `run_rxm` have different outcome shapes,
/// and `TmHeader` carries four fields where `RxmHeader` carries one. A shared helper would have to
/// abstract over two functions agreeing on nothing but their arity, to save ten lines that will
/// diverge further when either form gains a directive.
///
/// **What this cannot get wrong, and does not guard against:** the decode is reached only from the
/// `Halted` arm of the cursor's status, as `run_rxm` builds `RxmRun::Ran` only there, so a capped run is
/// never decoded; the cursor is stepped here rather than by `run_rxm` to keep the tags its words carry.
///
/// **THE FINAL DECODE HAS TWO FAILURE CAUSES WITH OPPOSITE FAULT ATTRIBUTIONS, MIRRORING
/// `run_char_file`'s.** A `result` directive the decode finds untrue of `rr` (and its heap) is
/// `DecodeFailure::Mismatch`, the file's fault: exit 1 (the README names the lies a function passes).
/// A decode past a limit under an otherwise-truthful header is `DecodeFailure::BudgetExhausted` — this
/// tool's limit: exit 2, naming the limits, never the header's type. `emit`'s own output can reach the
/// second cause on a completely honest header: a value nested past `MAX_VALUE_DEPTH` does, without the
/// type or the file being at fault in any way.
/// Both runners are driven by the SAME `DecodeFailure` rather than guessing an answer from which
/// artifact form asked.
fn run_rxm_artifact(
    src: &str,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let doc = redextape_core::tm::parse_rxm_full(src);
    let (program, header, ds) = (doc.program, doc.header, doc.diagnostics);
    if !ds.is_empty() {
        report::render(err, label, src, &ds, color)?;
        return Ok(Outcome::ProgramFailed);
    }
    let Some(program) = program else {
        writeln!(err, "error: `{label}` carries no program")?;
        return Ok(Outcome::ProgramFailed);
    };
    let errs = program.validate();
    if !errs.is_empty() {
        for e in &errs {
            writeln!(err, "error: `{label}`: {e}")?;
        }
        return Ok(Outcome::ProgramFailed);
    }
    let Some(header) = header else {
        writeln!(
            err,
            "error: `{label}` has no `result` directive\n  \
             the listing is a valid program and would run, but nothing declares the type of its \
             answer, so there is no way to print one\n  \
             re-emit it with `redextape emit --lang rxm`, which writes a header whenever the \
             program's result type can be expressed"
        )?;
        return Ok(Outcome::ToolFailed);
    };
    let mut run = redextape_core::trace::RxmCursor::new(&program, redextape_core::tm::rxm::DEFAULT_CAPS);
    for _ in run.by_ref() {}
    match run.status() {
        Some(redextape_core::trace::RxmStatus::Halted) => report_rxm_decode(
            redextape_core::tm::decode_rxm_ty_file_reason(
                run.rr(),
                run.rr_tag(),
                run.heap(),
                run.heap_tags(),
                &header.result,
            ),
            label,
            &header.result,
            out,
            err,
        ),
        Some(redextape_core::trace::RxmStatus::Faulted(m)) => {
            writeln!(err, "error: `{label}` faulted: {m}")?;
            Ok(Outcome::ProgramFailed)
        }
        Some(redextape_core::trace::RxmStatus::Capped(_)) | None => {
            writeln!(err, "error: `{label}` did not halt within the default step, stack or heap budget")?;
            Ok(Outcome::ProgramFailed)
        }
    }
}

/// `run_rxm_artifact`'s inner `match`, on the two `DecodeFailure` causes — the `.rxm` sibling of
/// `report_tm_decode`; see its doc for why this is a separate function instead of a real decode.
fn report_rxm_decode(
    result: Result<redextape_core::value::Value, redextape_core::tm::DecodeFailure>,
    label: &str,
    result_ty: &redextape_core::ty::Ty,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    match result {
        Ok(v) => {
            if let Some(text) =
                redextape_core::value::format_value_capped(&v, result_ty, redextape_core::value::MAX_PRINT_NODES)
            {
                writeln!(out, "{text}")?;
                Ok(Outcome::Ran)
            } else {
                writeln!(err, "error: `{label}` ran and decoded to a value, {}", too_large_to_print("file"))?;
                Ok(Outcome::ToolFailed)
            }
        }
        Err(redextape_core::tm::DecodeFailure::Mismatch) => {
            writeln!(
                err,
                "error: `{label}` ran, but its result does not decode as `{}`\n  \
                 the file is inconsistent: its header declares that result type and the value \
                 computed does not hold one",
                redextape_core::ty::show(result_ty)
            )?;
            Ok(Outcome::ProgramFailed)
        }
        Err(redextape_core::tm::DecodeFailure::BudgetExhausted) => {
            writeln!(err, "error: `{label}` ran and computed a result, {}", past_limits("decode", "Decoding", "file"))?;
            Ok(Outcome::ToolFailed)
        }
    }
}

fn run_reference(
    language: Language,
    options: Options,
    src: &str,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let Some((core, ty, _)) = analyzed(language, options, src, label, err, color)? else {
        return Ok(Outcome::ProgramFailed);
    };
    match redextape_core::interp::eval(&core) {
        Ok(v) => print_reference_value(language, &v, &ty, label, out, err),
        // `RuntimeError` is a struct with a public `message: String` and NO `Display` impl, so
        // `{e}` does not compile and `{e:?}` would print the struct wrapper. Read the field.
        Err(e) => {
            writeln!(err, "error: {}", e.message)?;
            Ok(Outcome::ProgramFailed)
        }
    }
}

/// `run_reference`'s "value in hand, print or refuse" step — extracted, like `report_tm_decode` and
/// `report_rxm_decode` above, so the too-large-to-print branch can be driven directly from a `Value`
/// fixture in a test rather than by running a program that builds one. This function needs nothing
/// but a `Value` to test.
///
/// **Reachable, and the most urgent of the three backend sites that cap (this, `print_lambda_value`
/// and `print_decoded_value`) — `Backend::Reference` is `#[default]`, so this is what `redextape run` does
/// with no flags at all.** It runs the tree-walking interpreter under `interp::DEFAULT_BUDGET` =
/// 5,000,000 steps. The interpreter's `Builtin::Tail` is `Ok((**t).clone())` — an `Rc` clone, O(1),
/// no allocation — structurally the SAME sharing mechanism as the rxm VM's `Instr::Tail`.
/// `nil`/`cons`/`tail`/`is_empty` are ordinary prelude builtins, and `while` iterates via a real Rust
/// loop without accumulating against `MAX_EVAL_DEPTH`, so an ordinary non-recursive `tails`-style
/// program builds an `m`-suffix shared value in O(m) interpreter steps. The quadratic breakeven
/// against `MAX_PRINT_NODES` is `m` ~= 4,471 (`m^2 + 3m + 1` ~= 20,000,000) — three to four orders of
/// magnitude below what 5,000,000 steps reach — so without the cap, `redextape run tails.rxt` with no
/// flags would hang on the uncapped walk (`format_value_capped` at `usize::MAX`).
fn print_reference_value(
    language: Language,
    v: &redextape_core::value::Value,
    ty: &redextape_core::ty::Ty,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    if let Some(text) = language.value_text(v, ty, redextape_core::value::MAX_PRINT_NODES) {
        writeln!(out, "{text}")?;
        Ok(Outcome::Ran)
    } else {
        writeln!(err, "error: `{label}` ran and computed a value, {}", past_limits("print", "Printing", "program"))?;
        Ok(Outcome::ToolFailed)
    }
}

/// Parse, typecheck and desugar, returning the `Core`, the result type every backend prints its answer at,
/// and `Program.curried` for the TM leg's cap hint; or render the errors and return `None`.
pub(crate) fn analyzed(
    language: Language,
    options: Options,
    src: &str,
    label: &str,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Option<(redextape_core::core::Core, redextape_core::ty::Ty, bool)>> {
    let (diagnostics, front) = redextape_core::front_end_with(language, options, src);
    let Some(front) = front else {
        report::render(err, label, src, &diagnostics, color)?;
        return Ok(None);
    };
    Ok(Some((front.prepared.into_core(), front.result_type, front.program.curried)))
}

fn run_lambda_backend(
    language: Language,
    options: Options,
    src: &str,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let Some((core, ty, _)) = analyzed(language, options, src, label, err, color)? else {
        return Ok(Outcome::ProgramFailed);
    };
    let term = match redextape_core::lambda::lower(&core) {
        Ok(t) => t,
        Err(e) => {
            writeln!(err, "error: {}", no_lambda_lowering(&e))?;
            return Ok(Outcome::ToolFailed);
        }
    };
    let stopped = match reduce_capped(&term, redextape_core::lambda::MAX_REDUCTION_STEPS) {
        Reduction::Normal(nf) => {
            return if let Some(v) = redextape_core::lambda::decode_lambda_ty(&nf, &ty) {
                print_lambda_value(language, &v, &ty, label, out, err)
            } else if let Some(v) =
                mentions_named(&ty).then(|| redextape_core::lambda::decode_lambda_ty_opaque(&nf, &ty)).flatten()
            {
                // A declared type holding a function prints as its value does, the function opaque:
                // `Inc(<fn>)` names the variant, which the normal form's λ text would hide.
                print_lambda_value(language, &v, &ty, label, out, err)
            } else if has_function(&ty) && !mentions_named(&ty) {
                print_normal_form(&nf, label, MAX_NORMAL_FORM_BYTES, out, err)
            } else {
                // Left for a value nested past `MAX_VALUE_DEPTH` or one whose named types nest too deep or cost too
                // much to expand, which the decoder folds into `None`, for a bare type variable that still
                // normalizes, and for a normal form that does not match its own type, which is a lowering defect.
                // A declared type holding a function is refused here too: its λ text would pass for the answer.
                // The line names no limit on the result's size, since this decoder has none.
                writeln!(
                    err,
                    "error: `--backend lambda` reduced `{label}` to a normal form, but cannot decode it as `{}`\n  \
                     Decoding limits how deep a result, and how large and how deep its types, can get; the value may \
                     be entirely valid — this is the tool's limit, not the program's",
                    language.type_text(&ty)
                )?;
                Ok(Outcome::ToolFailed)
            };
        }
        Reduction::Steps => format!(
            "reduction did not finish within {} steps (`MAX_REDUCTION_STEPS`)",
            redextape_core::lambda::MAX_REDUCTION_STEPS
        ),
        Reduction::Depth => format!(
            "reduction stopped where the term nested past {} levels (`MAX_TERM_DEPTH`)",
            redextape_core::lambda::reduce::MAX_TERM_DEPTH
        ),
    };
    writeln!(err, "error: {stopped}")?;
    if has_function(&ty) {
        // Printed rather than written out, since rxML spells a function its own way.
        let function = language
            .value_text(&redextape_core::value::Value::Function, &redextape_core::ty::Ty::Var(0), usize::MAX)
            .unwrap_or_default();
        writeln!(
            err,
            "  a function is reduced under its binders, so a body that recurses or loops, or takes the head \
             or tail of a list it is given, even behind an `is_empty` test, may have no normal form, \
             and a function that has one can still pass this limit first\n  \
             `--backend reference` does not reduce under a function: it prints one as `{function}`, if the program \
             ends without an error and within that backend's own limits"
        )?;
    }
    Ok(Outcome::ProgramFailed)
}

/// How a λ reduction ended. `LambdaRun::HitCap` folds two limits into one, and the user who meets one
/// needs its name to know what ran out: the count of steps, or the depth the term reached.
enum Reduction {
    Normal(redextape_core::lambda::LambdaTerm),
    Steps,
    Depth,
}

/// `reduce_to_normal_form`, keeping which limit stopped it. `MAX_TERM_DEPTH` is named only where the
/// cursor records that its depth guard fired, so no other producer of `HitCap` can read as depth.
fn reduce_capped(term: &redextape_core::lambda::LambdaTerm, cap: u64) -> Reduction {
    let mut cursor = redextape_core::trace::ZipperCursor::new(term, cap);
    while cursor.next().is_some() {}
    match cursor.status() {
        Some(redextape_core::lambda::Status::HitCap) if cursor.depth_capped() => Reduction::Depth,
        Some(redextape_core::lambda::Status::HitCap) => Reduction::Steps,
        _ => Reduction::Normal(cursor.term()),
    }
}

/// The most bytes of λ text `run --backend lambda` prints for a function's normal form, the web λ
/// view's `LAMBDA_BYTE_BUDGET`. A normal form is a shared graph, so its printed size has no bound in
/// its memory.
pub const MAX_NORMAL_FORM_BYTES: usize = 65_536;

/// Whether a result of type `ty` holds a function anywhere. The λ backend prints the term rather than a
/// decoded value only for such a result, and only where `mentions_named` is false: a function is a value
/// in the λ-calculus and has no other encoding. `ty::holds_function` reads a named type's fields from the
/// type's own declarations.
fn has_function(ty: &redextape_core::ty::Ty) -> bool {
    redextape_core::ty::holds_function(ty)
}

/// Whether `ty` names a declared type outside every function type. Such a result holding a function
/// decodes with the function opaque, and is refused where that decode fails; a function result, and any
/// other result holding one, prints its normal form.
fn mentions_named(ty: &redextape_core::ty::Ty) -> bool {
    use redextape_core::ty::Ty;
    match ty {
        Ty::Named(..) => true,
        Ty::WithDefs(_, root) => mentions_named(root),
        Ty::List(elem) => mentions_named(elem),
        Ty::Tuple(parts) => parts.iter().any(mentions_named),
        Ty::Fun(..) | Ty::Var(_) | Ty::Nat | Ty::Int | Ty::Bool | Ty::Unit | Ty::Char | Ty::String => false,
    }
}

/// Print a normal form whole, or refuse it. A term cut at the budget is not printed, because cut λ
/// text can reparse into a different, shorter term (`print_lambda_capped`'s doc), and a reader of
/// stdout would take it for the answer. The depth cap is the reducer's own, so a normal form it
/// returned is within it; a depth cut is still refused rather than trusted to be unreachable.
fn print_normal_form(
    nf: &redextape_core::lambda::LambdaTerm,
    label: &str,
    budget: usize,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    let (text, _, cut) =
        redextape_core::lambda::print_lambda_capped(nf, budget, redextape_core::lambda::reduce::MAX_TERM_DEPTH);
    let (size, limit) = match cut {
        None => {
            writeln!(out, "{text}")?;
            return Ok(Outcome::Ran);
        }
        Some(redextape_core::lambda::Cut::Bytes) => {
            ("large", format!("`MAX_NORMAL_FORM_BYTES` limits a printed normal form to {budget} bytes"))
        }
        Some(redextape_core::lambda::Cut::Depth) => {
            ("deep", "`MAX_TERM_DEPTH` limits how deeply a printed normal form may nest".to_string())
        }
    };
    writeln!(
        err,
        "error: `--backend lambda` reduced `{label}` to a normal form, but it is too {size} to print\n  \
         {limit}; the term may be entirely valid — this is the tool's limit, not the program's"
    )?;
    Ok(Outcome::ToolFailed)
}

/// `run_lambda_backend`'s "decoded value in hand, print or refuse" step — see
/// `print_reference_value`'s doc for why this is its own function rather than inline code.
///
/// **Mechanism present, unaddressed — capped precautionarily, not because reaching the cap here is
/// proven.** `decode_lambda_ty` counts no nodes, since a normal form is a finite tree already in memory.
/// That holds for the walk it performs, but `lambda/term.rs`'s `subst` shares rather than copies
/// (`Node::Var(k) if *k == j => s.clone()`, a refcount bump), and that module's own doc calls
/// `LambdaTerm` "STRUCTURALLY SHARED, AND THAT IS THE POINT" — the same graph-reduction mechanism
/// `Instr::Tail` uses, at the term level rather than the heap level. Whether that mechanism can build a
/// normal form whose decoded `Value` is logically enormous, the way a `.tm`/`.rxm` heap can, has never
/// been derived either way; this cap exists because that bound is UNESTABLISHED, not because a program
/// reaching it is known.
fn print_lambda_value(
    language: Language,
    v: &redextape_core::value::Value,
    ty: &redextape_core::ty::Ty,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    if let Some(text) = language.value_text(v, ty, redextape_core::value::MAX_PRINT_NODES) {
        writeln!(out, "{text}")?;
        Ok(Outcome::Ran)
    } else {
        writeln!(err, "error: `--backend lambda` decoded `{label}` to a value, {}", too_large_to_print("program"))?;
        Ok(Outcome::ToolFailed)
    }
}

/// How the machine `run --backend tm` built ended, of any kind.
enum MachineEnd {
    /// Halted, with the value its tapes hold, or `None` when they do not decode at the program's type.
    Halted(Option<redextape_core::value::Value>),
    /// Met `TM_DEFAULT_CAPS`.
    HitCap,
    /// Halted in its `overflow` state.
    Overflow,
    /// There is no machine to run, for this reason.
    Refused(String),
}

/// The program lowered once, with the passes asked for, then run on the machine asked for.
#[allow(clippy::too_many_arguments)]
fn run_tm_backend(
    language: Language,
    options: Options,
    opt: OptConfig,
    machine: MachineRequest,
    src: &str,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let Some((core, ty, curried)) = analyzed(language, options, src, label, err, color)? else {
        return Ok(Outcome::ProgramFailed);
    };
    let kind = machine.kind();
    let end = match redextape_core::tm::lower_program_with(&core, opt) {
        Ok(prog) => match kind.encoding() {
            Some(encoding) => run_char_machine(&prog, opt, encoding, &ty),
            None => run_symbolic_machine(&prog, opt, machine.reg_tapes.unwrap_or_default(), &ty),
        },
        Err(e) => MachineEnd::Refused(no_tm_lowering(&e)),
    };
    match end {
        MachineEnd::Halted(Some(v)) => print_decoded_value("tm", language, &v, &ty, label, out, err),
        // Left for tapes that do not match their own type, which is a lowering defect, and for a value past
        // `MAX_DECODE_NODES` or `MAX_VALUE_DEPTH`, or one whose named types nest too deep or cost too much to
        // expand, which the `_opaque` decoders fold into `None`. No other backend is suggested, since `reference`
        // prints under the same kinds of limit. Code 2, where `report_tm_decode` answers 1 for a file — that
        // asymmetry is deliberate and its reasoning is written out at `run_char_file`.
        MachineEnd::Halted(None) => {
            writeln!(
                err,
                "error: `--backend tm` cannot decode a result of type `{}` from the final tapes\n  {}",
                language.type_text(&ty),
                limits("Decoding", "program")
            )?;
            Ok(Outcome::ToolFailed)
        }
        MachineEnd::HitCap => {
            writeln!(err, "error: {}", default_caps_met())?;
            write_curried_hint(err, curried)?;
            Ok(Outcome::ProgramFailed)
        }
        MachineEnd::Overflow => report_overflow(kind, err),
        MachineEnd::Refused(why) => {
            writeln!(err, "error: {why}")?;
            Ok(Outcome::ToolFailed)
        }
    }
}

/// Runs `prog`, whose value has type `ty`, on the machine `encoding` builds, at the width the fitting search picks.
fn run_char_machine(
    prog: &redextape_core::tm::Program,
    opt: OptConfig,
    encoding: EncodingKind,
    ty: &redextape_core::ty::Ty,
) -> MachineEnd {
    use redextape_core::tm::{TM_DEFAULT_CAPS, TmRun, decode_tape_ty_opaque, run_tm_described_program_with};
    let (ended, header) = match run_tm_described_program_with(prog, opt, encoding, ty.clone(), TM_DEFAULT_CAPS) {
        Ok(d) => (d.run, Some(d.header)),
        Err(refused) => (refused, None),
    };
    match ended {
        // `_opaque`, so a function reads as one opaque value: the tape holds its heap cell, but nothing another
        // backend could name it by.
        TmRun::Ran { tapes } => {
            MachineEnd::Halted(header.and_then(|h| decode_tape_ty_opaque(&tapes, ty, &*h.encoding())))
        }
        TmRun::HitCap => MachineEnd::HitCap,
        TmRun::Overflow => MachineEnd::Overflow,
        TmRun::TooLarge => MachineEnd::Refused(too_large(&tm_too_large(prog))),
        TmRun::LowerError(e) => MachineEnd::Refused(no_tm_lowering(&e)),
    }
}

/// `run_char_machine` for the symbolic machine with `reg_tapes` register tapes, whose words and pairs rxm's own
/// decoder reads.
fn run_symbolic_machine(
    prog: &redextape_core::tm::Program,
    opt: OptConfig,
    reg_tapes: RegTapes,
    ty: &redextape_core::ty::Ty,
) -> MachineEnd {
    use redextape_core::tm::symbolic::{SymbolicRun, run_symbolic_program_with};
    match run_symbolic_program_with(prog, opt, reg_tapes, redextape_core::tm::TM_DEFAULT_CAPS) {
        Ok(SymbolicRun::Ran { outcome, .. }) => {
            MachineEnd::Halted(redextape_core::tm::decode_rxm_ty_opaque(&outcome, ty))
        }
        Ok(SymbolicRun::HitCap) => MachineEnd::HitCap,
        Ok(SymbolicRun::Overflow) => MachineEnd::Overflow,
        // Only a typed flag asks for a count here.
        Ok(SymbolicRun::TooLarge) => MachineEnd::Refused(too_large(&symbolic_too_large(reg_tapes, true))),
        Ok(SymbolicRun::LowerError(e)) => MachineEnd::Refused(no_tm_lowering(&e)),
        // `machine::reg_tapes_arg` refuses a count out of range before this.
        Err(e) => MachineEnd::Refused(e.to_string()),
    }
}

/// `why` the machine is too large, with what to do about it.
fn too_large(why: &str) -> String {
    format!("{why}\n  try `--backend reference`, or a smaller program")
}

/// Why `kind`'s machine, halted in its `overflow` state, gave no value.
///
/// **WHAT IT CAN SAY TURNS ON THE KIND.** A char machine halts there for a number too wide for the widest field its
/// encoding has and for a signed result past 64 bits alike, and its run does not tell the two apart. The first is
/// the tool's limit and the second the program's fault, so the message says that the program may be fine, and the
/// exit is 2, as `emit`'s is. A symbolic cell holds every number the language has, so there only a signed result
/// past 64 bits gets here, and on that every backend faults.
fn report_overflow(kind: MachineKind, err: &mut impl std::io::Write) -> std::io::Result<Outcome> {
    let remedy = match kind {
        MachineKind::Unary => "`--encoding binary` packs a far larger value into the same field",
        MachineKind::Binary => SYMBOLIC_HAS_NO_FIELD,
        MachineKind::Symbolic => {
            writeln!(err, "error: integer overflow: {SIGNED_OVERFLOW}")?;
            return Ok(Outcome::ProgramFailed);
        }
    };
    writeln!(
        err,
        "error: {} exceeded the widest tape field this encoding has ({} cells, `MAX_FIELD_WIDTH`)\n  \
         the program may be fine; {remedy}",
        redextape_core::tm::OVERFLOWING_NUMBER,
        redextape_core::tm::MAX_FIELD_WIDTH
    )?;
    Ok(Outcome::ToolFailed)
}

/// The "decoded value in hand, print or refuse" step of `run_tm_backend` and `run_native_backend`, which `backend`
/// names as `--backend` does — see `print_reference_value`'s doc for why this is its own function rather than
/// inline code.
///
/// **Unresolved, not shown safe — capped precautionarily.** Both decode with the memoized `decode_word_ty` that
/// `report_tm_decode` and `report_rxm_decode` already cap, and a run's caps bound its cells, not the decoded
/// value's LOGICAL size, which `MAX_PRINT_NODES` is for. Nobody has derived a bound that keeps a value here
/// under it.
pub(crate) fn print_decoded_value(
    backend: &str,
    language: Language,
    v: &redextape_core::value::Value,
    ty: &redextape_core::ty::Ty,
    label: &str,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
) -> std::io::Result<Outcome> {
    if let Some(text) = language.value_text(v, ty, redextape_core::value::MAX_PRINT_NODES) {
        writeln!(out, "{text}")?;
        Ok(Outcome::Ran)
    } else {
        writeln!(err, "error: `--backend {backend}` decoded `{label}` to a value, {}", too_large_to_print("program"))?;
        Ok(Outcome::ToolFailed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Command};
    use clap::Parser;
    use redextape_core::ty::Ty;
    use redextape_core::value::Value;
    use std::rc::Rc;

    /// How `reference`'s refusal to print ends, up to whose limit it is not.
    const PRINT_LIMITS: &str = "but it or its type is too large or too deep to print\n  Printing limits how large and \
                                how deep a result and its types can get; the value may be entirely valid — this is the \
                                tool's limit, not";
    /// How every refusal to print a decoded value ends, up to whose limit it is not.
    const PRINT_SIZE: &str = "but it is too large to print\n  Printing limits how large a result can get; the value \
                              may be entirely valid — this is the tool's limit, not";
    /// The second line of every refusal to decode a machine's result, up to whose limit it is not.
    const DECODE_LIMITS: &str = "Decoding limits how large and how deep a result and its types can get; the value may \
                                 be entirely valid — this is the tool's limit, not";

    /// The shape the `value::tests` fixture uses: 64 levels of self-sharing, 65
    /// allocations, 2^64 logical nodes — small enough to build here, but far too large for
    /// `format_value_capped` to walk within `MAX_PRINT_NODES`. Never printed by `format_value_capped` at
    /// `usize::MAX`; all five seam functions (`report_tm_decode`, `report_rxm_decode`,
    /// `print_reference_value`, `print_lambda_value`, `print_decoded_value`) route this through the
    /// cap only.
    fn tiny_but_logically_enormous_dag() -> Value {
        let mut v = Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Nil));
        for _ in 0..64 {
            let shared = Rc::new(v);
            v = Value::Cons(Rc::clone(&shared), Rc::new(Value::Cons(shared, Rc::new(Value::Nil))));
        }
        v
    }

    /// Every test gets its own `redextape_test_support::ScratchDir`, keyed by `case`. `cargo test` runs
    /// the tests in one binary on parallel threads, so they share a process id — a single shared path
    /// would let one test read another's source. That fails intermittently rather than outright, which
    /// is worse than a broken test. `filename` carries the extension, because that is what is dispatched
    /// on. The directory is done with (its content already read into `out`/`err`/`outcome`) by the time
    /// this function returns, so it is safe to remove it right here.
    fn run_case(case: &str, filename: &str, src: &str, backend: Option<Backend>) -> (String, String, Outcome) {
        run_case_with(case, filename, src, backend, Flags::default())
    }

    /// What the flags beside `--backend` ask for.
    type Flags = (OptRequest, MachineRequest, NativeRequest);

    /// What `redextape run p.rxt` reads from `flag`.
    fn typed(flag: &str) -> Flags {
        let Command::Run { codegen, cranelift_opt, encoding, reg_tapes, optimize, opt_level, pass_overrides, .. } =
            Cli::try_parse_from(["redextape", "run", "p.rxt", flag]).unwrap().command
        else {
            panic!("not run")
        };
        (
            OptRequest::from_flags(optimize, opt_level, &pass_overrides),
            MachineRequest { encoding, reg_tapes },
            NativeRequest { codegen, cranelift_opt },
        )
    }

    /// `run_case` with `flags`.
    fn run_case_with(
        case: &str,
        filename: &str,
        src: &str,
        backend: Option<Backend>,
        (opt, machine, native): Flags,
    ) -> (String, String, Outcome) {
        let dir = redextape_test_support::ScratchDir::new(&format!("cli-{case}")).unwrap();
        let p = dir.join(filename);
        std::fs::write(&p, src).unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome =
            run(&Input::from_arg(&p), backend, opt, machine, native, Options::default(), &mut out, &mut err, false)
                .unwrap();
        (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap(), outcome)
    }

    /// `run_case` under `--backend tm` and `machine`'s flags.
    fn run_on(case: &str, src: &str, machine: MachineRequest) -> (String, String, Outcome) {
        run_case_with(case, "p.rxt", src, Some(Backend::Tm), (OptRequest::default(), machine, NativeRequest::default()))
    }

    fn on(kind: MachineKind) -> MachineRequest {
        MachineRequest { encoding: Some(kind), reg_tapes: None }
    }

    #[test]
    fn a_value_program_prints_its_value_and_reports_ran() {
        let (out, err, outcome) = run_case("value", "p.rxt", "1 + 2", None);
        assert_eq!(out, "3\n");
        assert_eq!(err, "");
        assert!(matches!(outcome, Outcome::Ran));
    }

    #[test]
    fn a_type_error_is_the_programs_fault() {
        let (out, err, outcome) = run_case("type-error", "p.rxt", "1 + true", None);
        assert_eq!(out, "");
        assert!(!err.is_empty(), "a static failure must explain itself on stderr");
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    #[test]
    fn a_runtime_fault_is_also_the_programs_fault() {
        let (out, err, outcome) = run_case("fault", "p.rxt", "head(nil)", None);
        assert_eq!(out, "");
        assert_ne!(err, "");
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    /// A zero divisor faults as `head(nil)` does, and the reference's message names which operator.
    #[test]
    fn a_zero_divisor_is_the_programs_fault_and_names_it() {
        for (case, src, text) in [("div-zero", "7 / 0", "division by zero"), ("mod-zero", "7 % 0", "remainder by zero")]
        {
            let (out, err, outcome) = run_case(case, "p.rxt", src, None);
            assert_eq!(out, "", "{src}");
            assert!(err.contains(text), "{src}: the message names the fault, got: {err}");
            assert!(matches!(outcome, Outcome::ProgramFailed), "{src}");
        }
    }

    /// A `panic` faults as `head(nil)` does, and the line is its own text, verbatim, after `error: `; a bare
    /// `assert` says `assertion failed`.
    #[test]
    fn a_panic_or_a_failed_assert_is_the_programs_fault_and_says_its_text() {
        for (case, src, line) in [
            ("panic", r#"panic("boom")"#, "error: boom\n"),
            ("assert-message", r#"let x = 2; assert(x > 3, "x is small"); x"#, "error: x is small\n"),
            ("assert-bare", "let x = 2; assert(x > 3); x", "error: assertion failed\n"),
        ] {
            let (out, err, outcome) = run_case(case, "p.rxt", src, None);
            assert_eq!(out, "", "{src}");
            assert_eq!(err, line, "{src}");
            assert!(matches!(outcome, Outcome::ProgramFailed), "{src}");
        }
    }

    /// One division more than the TM lowers, each kept by its own `let`. The reference answers 50.
    fn too_many_divisions() -> String {
        let n = redextape_core::tm::lower_tm::MAX_DIV_INSTRS;
        let lets: Vec<String> = (0..=n).map(|i| format!("let x{i} = a / {};", i + 2)).collect();
        format!("let a = 100; {} x0", lets.join(" "))
    }

    /// Any other `TooLarge` is the state ceiling's and keeps the ceiling's sentence. A program the front end
    /// accepts takes a machine of about a million states to reach the ceiling end to end, so this asks for
    /// the sentence for a program the pre-checked bounds admit.
    #[test]
    fn a_program_the_pre_checked_bounds_admit_is_blamed_on_the_state_ceiling() {
        let (core, _, _) = analyzed(Language::Redextape, Options::default(), "1 + 2", "p.rxt", &mut Vec::new(), false)
            .unwrap()
            .unwrap();
        assert_eq!(
            tm_too_large(&redextape_core::tm::lower_program(&core).unwrap()),
            "this program lowers to more than 1000000 TM states\n  \
             the ceiling is `MAX_MACHINE_STATES`, and a short program can reach it, because one operation can take \
             thousands of states"
        );
    }

    /// Too many `/` and `%` is the tool's refusal, at exit 2, and its message names that count among the
    /// bounds the TM checks before building anything, not the state ceiling, which this program never
    /// reached.
    #[test]
    fn too_many_divisions_are_refused_by_their_count_not_the_state_ceiling() {
        let src = too_many_divisions();
        let (out, err, outcome) = run_case("too-many-divs", "p.rxt", &src, Some(Backend::Tm));
        assert_eq!(out, "");
        assert_eq!(
            err,
            "error: the TM backend refuses this program: its register file, call-frame bank, `*` count (over 32) \
             or `/` and `%` count (over 20) is too large\n  \
             try `--backend reference`, or a smaller program\n"
        );
        assert!(matches!(outcome, Outcome::ToolFailed));
        let (out, _, outcome) = run_case("too-many-divs-reference", "p.rxt", &src, None);
        assert_eq!(out, "50\n", "the program is fine");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// Every backend prints its answer at the type `analyzed` returns, so that must read the program in its
    /// own language: redextape cannot read an rxC program.
    #[test]
    fn the_result_type_is_read_in_the_programs_language() {
        let c = "list<nat> main() { return {1}; }";
        let ty = |language, src| {
            let analyzed = analyzed(language, Options::default(), src, "p", &mut Vec::new(), false);
            analyzed.unwrap().map(|(_, ty, _)| ty)
        };
        assert_eq!(ty(Language::C, c), Some(Ty::List(Box::new(Ty::Nat))));
        assert_eq!(ty(Language::Redextape, c), None);
        assert_eq!(ty(Language::Redextape, "(1, true)"), Some(Ty::Tuple(vec![Ty::Int, Ty::Bool])));
    }

    /// `Language::value_text` renders a closure as `<fn>` here, which is a RESULT rather than a failure:
    /// the program evaluated to a function, and an opaque value is how a backend reports one.
    #[test]
    fn a_function_typed_program_runs_and_prints_fn() {
        let (out, _err, outcome) = run_case("closure", "p.rxt", "|x| x + 1", None);
        assert_eq!(out, "<fn>\n");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// Function results, bare and in lists, each printed the same by the reference and the TM. The tape
    /// holds the function's heap cell but nothing another backend could name it by, so the TM reports
    /// what the reference does: that the result is a function.
    #[test]
    fn reference_and_tm_print_every_function_result_alike() {
        let cases = [
            ("|x| x + 1", "<fn>"),
            ("fn f(x) { x + 1 } f", "<fn>"),
            ("let g = |x| x; g", "<fn>"),
            ("[|x| x]", "[<fn>]"),
            ("let xs = [1, 2]; |y| head(xs) + y", "<fn>"),
        ];
        for (i, (src, want)) in cases.into_iter().enumerate() {
            for backend in [Backend::Reference, Backend::Tm] {
                let (out, err, outcome) = run_case(&format!("fn-result-{i}-{backend:?}"), "p.rxt", src, Some(backend));
                assert_eq!(out, format!("{want}\n"), "{backend:?} on {src}; stderr: {err}");
                assert_eq!(err, "", "{backend:?} on {src}");
                assert!(matches!(outcome, Outcome::Ran), "{backend:?} on {src}");
            }
        }
    }

    /// `head` alone is a builtin used as a value. The reference evaluates it to a function; rxm, which the TM and
    /// native code are built from, has no lowering for a builtin as a value, which is this tool's limit and not the
    /// program's fault.
    #[test]
    fn a_bare_builtin_is_a_function_to_the_reference_and_has_no_tm_lowering_or_native_code() {
        let (out, err, outcome) = run_case("builtin-ref", "p.rxt", "head", Some(Backend::Reference));
        assert_eq!(out, "<fn>\n", "stderr: {err}");
        assert!(matches!(outcome, Outcome::Ran));
        for (backend, refusal) in [
            (Backend::Tm, "error: this program has no TM lowering: "),
            (Backend::Native, "error: could not make native code for this program: "),
        ] {
            let (out, err, outcome) = run_case(&format!("builtin-{backend:?}"), "p.rxt", "head", Some(backend));
            assert_eq!(out, "");
            assert!(err.starts_with(refusal), "got: {err}");
            assert!(matches!(outcome, Outcome::ToolFailed));
        }
    }

    /// The oracle, as a test: four backends, one answer. This is the property the whole project is
    /// built on.
    #[test]
    fn all_four_backends_agree_on_a_value_program() {
        for backend in [Backend::Reference, Backend::Lambda, Backend::Tm, Backend::Native] {
            let (out, err, outcome) = run_case(&format!("agree-nat-{backend:?}"), "p.rxt", "1 + 2", Some(backend));
            assert_eq!(out, "3\n", "{backend:?} disagreed; stderr was: {err}");
            assert!(matches!(outcome, Outcome::Ran), "{backend:?} did not run");
        }
    }

    #[test]
    fn all_four_backends_agree_on_a_list_program() {
        for backend in [Backend::Reference, Backend::Lambda, Backend::Tm, Backend::Native] {
            let (out, err, outcome) = run_case(&format!("agree-list-{backend:?}"), "p.rxt", "[1, 2, 3]", Some(backend));
            assert_eq!(out, "[1, 2, 3]\n", "{backend:?} disagreed; stderr was: {err}");
            assert!(matches!(outcome, Outcome::Ran));
        }
    }

    /// A tuple is stored as the list of its parts, and each backend prints it by the program's type, the
    /// reference included.
    #[test]
    fn all_four_backends_print_a_tuple_by_its_type() {
        for backend in [Backend::Reference, Backend::Lambda, Backend::Tm, Backend::Native] {
            let (out, err, outcome) = run_case(&format!("agree-tuple-{backend:?}"), "p.rxt", "(1, [2])", Some(backend));
            assert_eq!(out, "(1, [2])\n", "{backend:?} disagreed; stderr was: {err}");
            assert!(matches!(outcome, Outcome::Ran));
        }
    }

    /// A tuple holding a function has no λ encoding to decode, so the λ backend prints its normal form, as it does
    /// for a bare function: read by the tuple's type, the function part would fail the decode.
    #[test]
    fn a_tuple_holding_a_function_prints_its_lambda_normal_form() {
        let (out, err, outcome) =
            run_case("tuple-fn-lambda", "p.rxt", "(|x: Nat| x + 1, (2, true).0)", Some(Backend::Lambda));
        assert_eq!(
            out,
            "λn. λc. c (λx. λf. λx0. x f (f x0)) (λn0. λc0. c0 (λs. s (λt. λf. f) (λf. λx. f (f x))) (λn1. λc1. n1))\n",
            "stderr: {err}"
        );
        assert_eq!(err, "");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// An `.rxm` artifact's header names a tuple type, which `redextape run` reads back and prints by.
    #[test]
    fn an_rxm_artifact_prints_a_tuple_by_its_header() {
        let src = "result (Nat, Bool)\n\n    li\tr0, #1\n    li\tr1, #0\n    nil\tr2\n    cons\tr1, r1, r2\n    cons\trr, r0, r1\n    halt\n";
        let (out, err, outcome) = run_case("rxm-tuple", "p.rxm", src, None);
        assert!(err.is_empty(), "no stderr: {err}");
        assert!(matches!(outcome, Outcome::Ran));
        assert_eq!(out, "(1, false)\n");
    }

    /// `|x| x + 1` types as `(Int) -> Int`. The tape holds the closure's heap cell, so `tm` reports a
    /// function, `<fn>`, as the reference does, and the run succeeds.
    #[test]
    fn a_function_typed_result_prints_fn_under_tm() {
        let (out, err, outcome) = run_case("closure-tm", "p.rxt", "|x| x + 1", Some(Backend::Tm));
        assert_eq!(out, "<fn>\n", "stderr: {err}");
        assert_eq!(err, "");
        assert!(matches!(outcome, Outcome::Ran), "tm must run");
    }

    /// A function is a value in the λ-calculus, so the λ backend answers with its normal form, the text
    /// `parse_lambda` reads back.
    #[test]
    fn a_function_typed_result_prints_its_lambda_normal_form() {
        let (out, err, outcome) = run_case("closure-lambda", "p.rxt", "|x: Nat| x + 1", Some(Backend::Lambda));
        assert_eq!(out, "λx. λf. λx0. x f (f x0)\n", "stderr: {err}");
        assert_eq!(err, "");
        assert!(matches!(outcome, Outcome::Ran));
        let (reparsed, ds) = redextape_core::lambda::parse_lambda(out.trim_end());
        assert!(ds.is_empty(), "the printed term must reparse cleanly: {ds:?}");
        let core = redextape_core::desugar::desugar(&redextape_core::parser::parse("|x: Nat| x + 1").0.unwrap());
        let redextape_core::lambda::LambdaRun::Reduced(nf) =
            redextape_core::lambda::run_lambda(&core, redextape_core::lambda::MAX_REDUCTION_STEPS)
        else {
            panic!("`|x| x + 1` must reduce")
        };
        assert_eq!(reparsed, Some(nf), "the printed text must read back as the term reduced");
    }

    /// A function inside a list is as undecodable as a bare one, so the rule is "holds a function",
    /// not "is a function".
    #[test]
    fn a_list_of_functions_prints_its_lambda_normal_form() {
        let (out, err, outcome) = run_case("closure-list", "p.rxt", "[|x| x]", Some(Backend::Lambda));
        assert_eq!(out, "λn. λc. c (λx. x) (λn0. λc0. n0)\n", "stderr: {err}");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// A declared type named only inside a function type doesn't make a result print as a value (`mentions_named`), so
    /// a function over one, bare or in a list, prints its normal form.
    #[test]
    fn a_function_over_a_declared_type_prints_its_lambda_normal_form() {
        for (result, text) in [("|o: Op| o", "λo. o\n"), ("[|o: Op| o]", "λn. λc. c (λo. o) (λn0. λc0. n0)\n")] {
            let src = format!("enum Op {{ Inc(fn(Nat) -> Nat), Const(Nat) }} {result}");
            let (out, err, outcome) = run_case("closure-over-enum", "p.rxt", &src, Some(Backend::Lambda));
            assert_eq!(out, text, "{result}: {err}");
            assert!(matches!(outcome, Outcome::Ran), "{result}");
        }
    }

    /// A type with an encoding can hold a value nested too deep to decode, or one whose types nest too deep or cost too
    /// much to expand, so the refusal names those limits.
    #[test]
    fn a_lambda_value_past_a_decode_limit_is_the_tools_limit() {
        let (rxt, rxml) = (doubling_type(Language::Redextape), doubling_type(Language::Ml));
        let nested = nesting_type(1, 64);
        let cases = [
            (
                "p.rxt",
                "T",
                "struct T { kids: List<T> } fn w(t: T) -> T { T { kids: [t] } } fn w4(t: T) -> T { w(w(w(w(t)))) } \
                 fn w16(t: T) -> T { w4(w4(w4(w4(t)))) } fn w64(t: T) -> T { w16(w16(w16(w16(t)))) } \
                 w64(w64(w64(w64(T { kids: [] }))))",
            ),
            (
                "p.rxc",
                "struct t",
                "struct t { list<struct t> kids; }; struct t w(struct t a) { return (struct t){.kids = {a}}; } \
                 struct t w4(struct t a) { return w(w(w(w(a)))); } \
                 struct t w16(struct t a) { return w4(w4(w4(w4(a)))); } \
                 struct t w64(struct t a) { return w16(w16(w16(w16(a)))); } \
                 struct t main() { return w64(w64(w64(w64((struct t){.kids = {}})))); }",
            ),
            (
                "p.rxml",
                "t",
                "type t = { kids : t list } let w (a : t) = { kids = [a] } let w4 a = w (w (w (w a))) \
                 let w16 a = w4 (w4 (w4 (w4 a))) let w64 a = w16 (w16 (w16 (w16 a))) \
                 let main = w64 (w64 (w64 (w64 { kids = [] })))",
            ),
            ("p.rxt", "P<Nat>", rxt.as_str()),
            ("p.rxml", "'a p", rxml.as_str()),
            ("p.rxt", "P<Nat>", nested.as_str()),
        ];
        for (filename, ty, src) in cases {
            assert_lambda_decode_is_refused(filename, ty, src);
        }
    }

    /// A declared type that holds a function prints as a value, so past a decode limit it is refused as any other value
    /// is. Its λ text, which a bare function prints, would pass for the answer with no word of the limit. rxC has no
    /// function types, so it cannot write one.
    #[test]
    fn a_declared_type_holding_a_function_past_a_decode_limit_is_the_tools_limit() {
        let rxt = "P<(Nat) -> Nat>";
        let over_functions = |src: String| src.replace("P<Nat>", "P<fn(Nat) -> Nat>");
        let doubling = over_functions(doubling_type(Language::Redextape));
        let ml_doubling =
            doubling_type(Language::Ml).replace("let main =", "let v : (nat -> nat) p =") + " let main = v";
        let nested = over_functions(nesting_type(1, 63));
        let ml_nested = format!(
            "type 'a p = Z of 'a list | S of ('a list) p let v : (nat -> nat) p = {}Z []{} let main = v",
            "S (".repeat(63),
            ")".repeat(63)
        );
        let wraps = "struct T { kids: List<T>, f: fn(Nat) -> Nat } fn w(t: T) -> T { T { kids: [t], f: |x| x } } \
                     fn w4(t: T) -> T { w(w(w(w(t)))) } fn w16(t: T) -> T { w4(w4(w4(w4(t)))) } \
                     fn w64(t: T) -> T { w16(w16(w16(w16(t)))) }";
        let deep = "w64(w64(w64(w64(T { kids: [], f: |x| x }))))";
        let (at_root, in_a_tuple) = (format!("{wraps} {deep}"), format!("{wraps} (|x: Nat| x, {deep})"));
        let cases = [
            ("p.rxt", "T", at_root.as_str()),
            ("p.rxt", "((Nat) -> Nat, T)", in_a_tuple.as_str()),
            (
                "p.rxml",
                "t",
                "type t = { kids : t list; f : nat -> nat } let w (a : t) = { kids = [a]; f = fun x -> x } \
                 let w4 a = w (w (w (w a))) let w16 a = w4 (w4 (w4 (w4 a))) let w64 a = w16 (w16 (w16 (w16 a))) \
                 let main = w64 (w64 (w64 (w64 { kids = []; f = fun x -> x })))",
            ),
            ("p.rxt", rxt, doubling.as_str()),
            ("p.rxml", "(nat -> nat) p", ml_doubling.as_str()),
            ("p.rxt", rxt, nested.as_str()),
            ("p.rxml", "(nat -> nat) p", ml_nested.as_str()),
        ];
        for (filename, ty, src) in cases {
            assert_lambda_decode_is_refused(filename, ty, src);
        }
        // The function type is a level of its own, so this limit comes one `S` sooner than over `Nat`.
        let within = over_functions(nesting_type(1, 62));
        let (out, err, outcome) = run_case("lambda-decode-limit", "p.rxt", &within, Some(Backend::Lambda));
        assert_eq!(out, format!("{}Z([]){}\n", "S(".repeat(62), ")".repeat(62)), "one level less prints: {err}");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// `src` reduces on λ to a normal form that a limit keeps from decoding as `ty`: nothing on stdout, the limits on
    /// stderr, and exit 2.
    fn assert_lambda_decode_is_refused(filename: &str, ty: &str, src: &str) {
        let (out, err, outcome) = run_case("lambda-decode-limit", filename, src, Some(Backend::Lambda));
        assert_eq!(out, "", "{filename}: {ty}");
        assert!(
            err.starts_with("error: `--backend lambda` reduced `")
                && err.ends_with(&format!(
                    "to a normal form, but cannot decode it as `{ty}`\n  Decoding limits how deep a result, and how \
                     large and how deep its types, can get; the value may be entirely valid — this is the tool's \
                     limit, not the program's\n"
                )),
            "{filename}: {ty}: {err}"
        );
        assert!(
            matches!(outcome, Outcome::ToolFailed),
            "{filename}: {ty}: the tool's limit, not the program's: exit 2"
        );
    }

    /// A value small and shallow enough for every other limit, whose type doubles with each `S` until expanding it
    /// costs too much.
    fn doubling_type(language: Language) -> String {
        let close = ")".repeat(12);
        if language == Language::Ml {
            let open = "S (".repeat(12);
            format!("type 'a p = Z of 'a list | S of ('a * 'a) p let main = {open}Z []{close}")
        } else {
            let open = "P::S(".repeat(12);
            format!("enum P<T> {{ Z(List<T>), S(P<(T, T)>) }} let p: P<Nat> = {open}P::Z([]){close}; p")
        }
    }

    /// A value small and shallow enough for every other limit, whose type nests `lists` deeper with each of `layers`
    /// `S`. It is refused where `lists` times `layers` reaches `MAX_TY_DEPTH`, 64.
    fn nesting_type(lists: usize, layers: usize) -> String {
        let deeper = format!("{}T{}", "List<".repeat(lists), ">".repeat(lists));
        let (open, close) = ("P::S(".repeat(layers), ")".repeat(layers));
        format!("enum P<T> {{ Z(List<T>), S(P<{deeper}>) }} let p: P<Nat> = {open}P::Z([]){close}; p")
    }

    /// The printer stops at the limit on depth or at either one on types as it does at the one on size, so the refusal
    /// names them all.
    #[test]
    fn a_reference_value_past_the_depth_or_a_type_limit_is_refused_by_every_limits_name() {
        let deep = "enum N { Z, S(N) } let mut n = N::Z; for _i in 0..512 { n = N::S(n); } n";
        for src in [deep.to_string(), doubling_type(Language::Redextape), nesting_type(1, 64)] {
            let (out, err, outcome) = run_case("reference-print-limit", "p.rxt", &src, None);
            assert_eq!(out, "", "{src}");
            assert!(
                err.ends_with(&format!(" ran and computed a value, {PRINT_LIMITS} the program's\n")),
                "{src}: {err}"
            );
            assert!(matches!(outcome, Outcome::ToolFailed), "{src}: the tool's limit, not the program's: exit 2");
        }
        let (out, err, _) = run_case("reference-print-limit", "p.rxt", &nesting_type(1, 63), None);
        assert_eq!(out, format!("{}Z([]){}\n", "S(".repeat(63), ")".repeat(63)), "one level less prints: {err}");
    }

    /// `reference` refuses to print a value past a limit that stops the tape's decode, so the refusal does not send the
    /// reader there. A value nested past `MAX_VALUE_DEPTH` gets as far as a decode on the symbolic machine alone: it
    /// holds more heap cells than a unary address can count, and the binary machine meets the step cap before it halts.
    #[test]
    fn a_tm_value_past_a_decode_limit_is_not_promised_from_another_backend() {
        let deep = "enum N { Z, S(N) } let mut n = N::Z; for _i in 0..512 { n = N::S(n); } n";
        let mut runs = vec![(MachineKind::Symbolic, deep.to_string(), "N")];
        for &kind in MachineKind::ALL {
            runs.extend([doubling_type(Language::Redextape), nesting_type(4, 16)].map(|src| (kind, src, "P<Nat>")));
        }
        for (kind, src, ty) in runs {
            let (out, err, outcome) = run_on("tm-decode-limit", &src, on(kind));
            assert_eq!(out, "", "{kind:?}: {src}");
            assert_eq!(
                err,
                format!(
                    "error: `--backend tm` cannot decode a result of type `{ty}` from the final tapes\n  \
                     {DECODE_LIMITS} the program's\n"
                ),
                "{kind:?}: {src}"
            );
            assert!(
                matches!(outcome, Outcome::ToolFailed),
                "{kind:?}: {src}: the tool's limit, not the program's: exit 2"
            );
        }
    }

    /// The native sibling of the test above.
    #[test]
    fn a_native_value_past_a_decode_limit_is_the_tools_limit() {
        let deep = "enum N { Z, S(N) } let mut n = N::Z; for _i in 0..512 { n = N::S(n); } n".to_string();
        for (src, ty) in [(deep, "N"), (doubling_type(Language::Redextape), "P<Nat>"), (nesting_type(4, 16), "P<Nat>")]
        {
            let (out, err, outcome) = run_case("native-decode-limit", "p.rxt", &src, Some(Backend::Native));
            assert_eq!(out, "", "{src}");
            assert_eq!(
                err,
                format!(
                    "error: `--backend native` cannot decode a result of type `{ty}`\n  {DECODE_LIMITS} the \
                     program's\n"
                ),
                "{src}"
            );
            assert!(matches!(outcome, Outcome::ToolFailed), "{src}: the tool's limit, not the program's: exit 2");
        }
    }

    /// Normal order reduces under binders, so `fact` returned unapplied unfolds without end, each
    /// unfolding a level deeper. It stops at a cap as any program does, exit 1, the message names the
    /// cap that fired, and it says why a function can stop there.
    #[test]
    fn a_function_with_no_normal_form_stops_at_the_cap_and_says_why() {
        let src = "fn fact(n: Nat) -> Nat { if n == 0 { 1 } else { n * fact(n - 1) } } fact";
        let (out, err, outcome) = run_case("closure-no-nf", "p.rxt", src, Some(Backend::Lambda));
        assert_eq!(out, "");
        assert!(err.contains("MAX_TERM_DEPTH"), "the cap that fired must be named, got: {err}");
        assert!(err.contains("reduced under its binders"), "a function's cap must say why, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    /// The hint may not promise an answer from `reference`: that backend prints `fact` as a function, in the language's
    /// own spelling, but gives up on a recursion that never ends and stops at an error.
    #[test]
    fn the_hint_after_a_capped_function_holds_where_reference_gives_no_answer() {
        let cases = [
            ("p.rxt", "fn fact(n: Nat) -> Nat { if n == 0 { 1 } else { n * fact(n - 1) } } fact", "<fn>", true),
            ("p.rxt", "fn f(n: Nat) -> fn(Nat) -> Nat { f(n) } f(0)", "<fn>", false),
            ("p.rxt", "let f: fn(Nat) -> Nat = head([]); f", "<fn>", false),
            ("p.rxml", "let rec f (x : int) : int list = x :: f x let main = f", "<fun>", true),
        ];
        for (filename, src, function, answered) in cases {
            let (out, err, outcome) = run_case("function-hint-lambda", filename, src, Some(Backend::Lambda));
            assert_eq!(out, "", "{src}");
            assert!(
                err.ends_with(&format!(
                    "\n  `--backend reference` does not reduce under a function: it prints one as `{function}`, if the \
                     program ends without an error and within that backend's own limits\n"
                )),
                "{src}: {err}"
            );
            assert!(matches!(outcome, Outcome::ProgramFailed), "{src}");
            let answer = if answered { format!("{function}\n") } else { String::new() };
            let (out, err, outcome) = run_case("function-hint-reference", filename, src, Some(Backend::Reference));
            assert_eq!(out, answer, "{src}: {err}");
            assert_eq!(matches!(outcome, Outcome::Ran), answered, "{src}: {err}");
        }
    }

    /// `head` and `tail` hold a diverging term in their nil branch, which reduction under a binder
    /// reaches whenever the list is the function's argument, guarded or not. Neither program recurses
    /// or loops, so the hint must name this case on its own.
    #[test]
    fn a_function_that_takes_the_head_of_its_argument_stops_at_the_cap_and_says_why() {
        for (i, src) in ["head", "|l| if is_empty(l) { 0 } else { head(l) }"].into_iter().enumerate() {
            let (out, err, outcome) = run_case(&format!("head-no-nf-{i}"), "p.rxt", src, Some(Backend::Lambda));
            assert_eq!(out, "", "{src}");
            assert!(err.contains("MAX_REDUCTION_STEPS"), "the cap that fired must be named for {src}, got: {err}");
            assert!(err.contains("takes the head or tail of a list it is given"), "{src} got: {err}");
            assert!(err.contains("may have no normal form"), "{src} got: {err}");
            assert!(matches!(outcome, Outcome::ProgramFailed), "{src}");
        }
    }

    /// The hint is about functions: a value-typed program at a cap is told only the cap.
    #[test]
    fn a_value_program_at_the_cap_gets_no_function_hint() {
        let src = "let mut a = 0; while true { a = a + 1; } a";
        let (out, err, outcome) = run_case("loop-no-hint", "p.rxt", src, Some(Backend::Lambda));
        assert_eq!(out, "");
        assert!(err.starts_with("error: reduction "), "the cap must be reported, got: {err}");
        assert!(!err.contains("reduced under its binders"), "a value program must not get the hint, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    fn lowered(src: &str) -> redextape_core::lambda::LambdaTerm {
        let core = redextape_core::desugar::desugar(&redextape_core::parser::parse(src).0.unwrap());
        redextape_core::lambda::lower(&core).unwrap()
    }

    /// The two caps `HitCap` folds together, told apart: a loop that stays shallow runs out of steps,
    /// and a recursive function unfolding under its binder runs out of depth with steps to spare.
    #[test]
    fn a_capped_reduction_names_the_limit_that_stopped_it() {
        let spin = lowered("fn spin(n) { spin(n) } spin(0)");
        assert!(matches!(reduce_capped(&spin, 1_000), Reduction::Steps), "a shallow loop must run out of steps");
        let fact = lowered("fn fact(n: Nat) -> Nat { if n == 0 { 1 } else { n * fact(n - 1) } } fact");
        assert!(
            matches!(reduce_capped(&fact, redextape_core::lambda::MAX_REDUCTION_STEPS), Reduction::Depth),
            "an unfolding function must run out of depth"
        );
        assert!(matches!(reduce_capped(&lowered("1 + 2"), 1_000), Reduction::Normal(_)));
    }

    /// Six Bool arguments choose among seven Church numerals, so the normal form holds all seven and
    /// prints past `MAX_NORMAL_FORM_BYTES`. A cut term could reparse as a different one, so none is
    /// printed.
    #[test]
    fn a_normal_form_past_the_print_budget_is_refused_not_cut() {
        let src = "|a| |b| |c| |d| |e| |g| if a { 2500 } else { if b { 2500 } else { if c { 2500 } else { \
                   if d { 2500 } else { if e { 2500 } else { if g { 2500 } else { 2500 } } } } } }";
        let (out, err, outcome) = run_case("closure-too-large", "p.rxt", src, Some(Backend::Lambda));
        assert_eq!(out, "", "a refused normal form must print nothing");
        assert!(err.contains("but it is too large to print\n"), "got: {err}");
        assert!(err.contains("MAX_NORMAL_FORM_BYTES"), "the message must name the tool's own limit, got: {err}");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
    }

    /// The reducer's depth guard keeps a normal form it returns within the printer's depth cap, so no
    /// program reaches this refusal; a term built past the cap and handed to the printer does.
    #[test]
    fn a_normal_form_past_the_print_depth_is_refused_not_cut() {
        let depth = u64::from(redextape_core::lambda::reduce::MAX_TERM_DEPTH);
        let deep = redextape_core::lambda::encode::church(depth + 10);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = print_normal_form(&deep, "p.rxt", usize::MAX, &mut out, &mut err).unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(out.is_empty(), "a refused normal form must print nothing");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        assert!(err.contains("but it is too deep to print\n  `MAX_TERM_DEPTH`"), "the message must name depth: {err}");
    }

    /// The checked-in fixture is a real 464-line machine written by `examples/regen_fixtures.rs`
    /// through the same printer `emit` uses, so this asserts the artifact path without depending on
    /// `emit` being correct.
    #[test]
    fn a_checked_in_tm_fixture_runs_to_its_value() {
        let text = include_str!("../../redextape-core/tests/fixtures/list_1_2.tm");
        let (out, err, outcome) = run_case("fixture", "m.tm", text, None);
        assert_eq!(out, "[1, 2]\n", "stderr: {err}");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// A hand-written machine whose start state loops forever (self-transition, no accept state ever
    /// reached): `simulate_final` returns `Status::HitCap` once it exhausts `TM_DEFAULT_CAPS`, and that must
    /// be handled BEFORE decoding — a capped run is the program's fault (exit 1 means the program, exit 2 means
    /// the tool), not a "tapes don't decode" tool limitation.
    #[test]
    fn a_capped_tm_artifact_is_the_programs_fault_not_a_decode_failure() {
        let text = "tapes 1\nstart loop\nversion 1\nencoding unary\nwidth 1\nslots 0\nresult Nat\n\n\
                    state loop:\n  \
                    [*] -> write [*], move [S], goto loop\n";
        let (out, err, outcome) = run_case("hitcap", "m.tm", text, None);
        assert_eq!(out, "", "a capped run must print no value");
        assert!(err.contains("did not halt"), "stderr must name the cap, not the result type, got: {err}");
        assert!(!err.contains("decode"), "stderr must not blame decoding, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "a capped run is the program's fault");
    }

    /// `M.TM` is as much an artifact as `m.tm`. A dispatch that tested `e == "tm"` byte-for-byte would
    /// send an uppercase extension to the `.rxt` lexer: exit 1 and a cascade of parse errors, which
    /// claims a valid file is a broken program.
    #[test]
    fn an_uppercase_tm_extension_is_still_an_artifact() {
        let text = include_str!("../../redextape-core/tests/fixtures/list_1_2.tm");
        let (out, err, outcome) = run_case("uppercase-ext", "M.TM", text, None);
        assert_eq!(out, "[1, 2]\n", "stderr: {err}");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// **A λ TERM IS REFUSED FOR WHAT IT IS, IN EITHER CASE AND UNDER ANY BACKEND.** Read as `.rxt`, the
    /// term `emit --lang lambda` writes for `1 + 2` raises a lexer error at every `λ` and exits 1, which
    /// blames a valid file on the program. The extension is matched the way `M.TM`'s is above.
    #[test]
    fn an_rxlambda_file_is_refused_before_it_is_parsed() {
        let term = "(λm. λn. λf. λx. m f (n f x)) (λf. λx. f x) (λf. λx. f (f x))\n";
        for (filename, backend) in [("q.rxlambda", None), ("Q.RXLAMBDA", None), ("q.rxlambda", Some(Backend::Lambda))] {
            let (out, err, outcome) = run_case(&format!("rxlambda-{filename}-{backend:?}"), filename, term, backend);
            assert_eq!(out, "", "{filename} {backend:?}");
            assert!(err.contains("is a λ term, which `run` does not take"), "{filename} {backend:?} got: {err}");
            assert!(!err.contains("unexpected character"), "{filename} {backend:?} was lexed: {err}");
            assert!(matches!(outcome, Outcome::ToolFailed), "{filename} {backend:?}: the tool cannot answer, exit 2");
        }
        // A file that does not exist gets the λ refusal, not the read error, so the refusal comes first.
        let dir = redextape_test_support::ScratchDir::new("cli-rxlambda-missing").unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = run(
            &Input::from_arg(&dir.join("nope.rxlambda")),
            None,
            OptRequest::default(),
            MachineRequest::default(),
            NativeRequest::default(),
            Options::default(),
            &mut out,
            &mut err,
            false,
        )
        .unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("is a λ term, which `run` does not take"), "refused before the read: {err}");
        assert!(matches!(outcome, Outcome::ToolFailed));
        assert_eq!(out, [] as [u8; 0]);
    }

    /// A listing of native code is refused as a λ term is: by its extension, in either case and under any
    /// backend. Its text would raise parse errors as a program.
    #[test]
    fn a_native_listing_is_refused_before_it_is_parsed() {
        let clif = "; $main\nfunction u0:15(i64) -> i64 system_v {\nblock0(v0: i64):\n    return v0\n}\n";
        for (filename, noun, backend) in [
            ("p.clif", "a clif listing", None),
            ("P.CLIF", "a clif listing", Some(Backend::Native)),
            ("p.ll", "an LLVM IR listing", None),
            ("p.s", "an assembly listing", Some(Backend::Reference)),
        ] {
            let (out, err, outcome) = run_case(&format!("listing-{filename}"), filename, clif, backend);
            assert_eq!(out, "", "{filename}");
            assert!(err.contains(&format!("is {noun}, which `run` does not take")), "{filename} got: {err}");
            assert!(!err.contains("Error"), "{filename} was parsed as a program: {err}");
            assert!(matches!(outcome, Outcome::ToolFailed), "{filename}: the tool cannot answer, exit 2");
        }
    }

    /// **THE FILE'S FAULT, NOT THE TOOL'S.** A header's `result` is a promise about the tapes. The parser
    /// refuses a `result` type it cannot read, so the file's fault that is left for the decode is tapes
    /// that disagree with the type it declares itself. This machine accepts immediately, leaving a blank
    /// tape that is no `Nat`.
    #[test]
    fn tapes_that_contradict_the_headers_own_result_type_are_the_files_fault() {
        let text = "tapes 1\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 0\nresult Nat\n\n\
                    state s: accept\n";
        let (out, err, outcome) = run_case("decode-mismatch", "m.tm", text, None);
        assert_eq!(out, "");
        assert!(err.contains("its header declares"), "the message must blame the file, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "a self-contradicting file is exit 1, not 2");
    }

    /// A function header is a promise like any other: `result (Nat) -> Nat` over `rr = 0`, which
    /// addresses no heap cell, is the file's lie, exit 1, in the message every `Mismatch` gets.
    #[test]
    fn an_rxm_artifact_whose_function_header_lies_is_the_files_fault() {
        let text = "result (Nat) -> Nat\n\n    li\trr, #0\n    halt\n";
        let (out, err, outcome) = run_case("rxm-lying-function-header", "p.rxm", text, None);
        assert_eq!(out, "");
        assert!(err.contains("its result does not decode as `(Nat) -> Nat`"), "the file's lie, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "the file's fault: exit 1");
    }

    /// A reduced file runs under the steps its own header records, not `TM_DEFAULT_CAPS`. This machine
    /// reaches its accept state after 10 steps, well inside the default cap, and its header records 5, so
    /// it is refused at 5 and the message says whose count that was.
    #[test]
    fn a_reduced_file_that_does_not_halt_within_its_own_steps_is_the_files_fault() {
        use std::fmt::Write as _;
        let mut text = String::from(
            "tapes 1\nstart w0\nversion 2\nencoding unary\nwidth 4\nslots 0\nresult Nat\nreduced single-tape 5\nsteps 5\n\n",
        );
        for i in 0..10 {
            let next = if i == 9 { "done".to_owned() } else { format!("w{}", i + 1) };
            writeln!(text, "state w{i}:\n  [*] -> write [*], move [R], goto {next}").unwrap();
        }
        text.push_str("state done: accept\n");
        let (out, err, outcome) = run_case("reduced-hitcap", "m.tm", &text, None);
        assert_eq!(out, "");
        assert!(err.contains("did not halt within the 5 steps its header records"), "got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    /// A reduction's run ends in an accept state, so a halt anywhere else, a stuck state included, has no
    /// value on its tapes — even when those tapes happen to decode.
    #[test]
    fn a_reduced_file_that_halts_outside_an_accept_state_is_the_files_fault() {
        let text = "tapes 1\nstart stuck\nversion 2\nencoding unary\nwidth 4\nslots 0\nresult Nat\n\
                    reduced single-tape 5\nsteps 1\n\n\
                    state stuck:\n";
        let (out, err, outcome) = run_case("reduced-stuck", "m.tm", text, None);
        assert_eq!(out, "");
        assert!(err.contains("halted in `stuck`, which is not an accept state"), "got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    /// A file built at a width too narrow for `40 + 2` halts in `overflow`, and its truncated tapes decode
    /// to a wrong value without complaint, so printing nothing at exit 2 is the only honest answer.
    #[test]
    fn a_tm_artifact_that_overflows_its_field_is_the_tools_limit() {
        let core = redextape_core::desugar::desugar(&redextape_core::parser::parse("40 + 2").0.unwrap());
        let d = redextape_core::tm::run_tm_described_at(
            &core,
            redextape_core::tm::EncodingKind::Unary,
            redextape_core::ty::Ty::Nat,
            redextape_core::tm::TM_DEFAULT_CAPS,
            redextape_core::tm::MIN_FIELD_WIDTH,
        )
        .unwrap();
        assert!(matches!(d.run, redextape_core::tm::TmRun::Overflow), "the premise: {:?}", d.run);
        let text = redextape_core::tm::print_tm_with(&d.machine, &d.header);
        let (out, err, outcome) = run_case("tm-overflow", "m.tm", &text, None);
        assert_eq!(out, "", "no value may be printed from truncated fields");
        assert!(err.contains("halted in its `overflow` state"), "got: {err}");
        assert!(err.contains(redextape_core::tm::OVERFLOWING_NUMBER), "naming whatever outgrew the field: {err}");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the file's: exit 2");
    }

    /// The overflow guard is never an accept state, so a hand-written file is free to call its accept state
    /// `overflow`: the same machine as the fixture, with only its state names swapped, runs to the same value.
    #[test]
    fn an_accept_state_named_overflow_is_not_the_overflow_guard() {
        let fixture = include_str!("../../redextape-core/tests/fixtures/list_1_2.tm");
        assert_eq!(fixture.matches("state halt: accept").count(), 1, "the premise: `halt` is the accept state");
        let text = fixture.replace("overflow", "ovf").replace("halt", "overflow");
        assert!(text.contains("state overflow: accept"), "the premise: the accept state is now `overflow`");
        let (out, err, outcome) = run_case("accept-named-overflow", "m.tm", &text, None);
        assert_eq!(out, "[1, 2]\n", "stderr: {err}");
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// Counts past what unary's widest field holds and well within what binary's does.
    const COUNT_TO_300: &str = "let mut i = 0; let mut n = 0; while i < 300 { n = n + 1; i = i + 1; } n";

    /// A program whose count outgrows unary's widest field, on the unary machine: the program is fine and
    /// `reference` answers it, so the overflow is the tool's limit.
    #[test]
    fn a_tm_run_that_overflows_the_widest_field_is_the_tools_limit() {
        let (out, err, outcome) = run_on("tm-run-overflow", COUNT_TO_300, on(MachineKind::Unary));
        assert_eq!(out, "");
        assert!(err.contains("exceeded the widest tape field"), "got: {err}");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        let (out, _, _) = run_case("tm-run-overflow-reference", "p.rxt", COUNT_TO_300, None);
        assert_eq!(out, "300\n", "the reference backend answers the same program");
    }

    /// With no `--encoding`, a count no unary field holds is answered.
    #[test]
    fn run_backend_tm_defaults_to_binary() {
        let (out, err, outcome) = run_on("default-binary", COUNT_TO_300, MachineRequest::default());
        assert_eq!((out.as_str(), err.as_str()), ("300\n", ""));
        assert!(matches!(outcome, Outcome::Ran));
    }

    /// The default is `DEFAULT_ENCODING`, whose machine this program overflows and whose remedy is that kind's own.
    #[test]
    fn an_omitted_encoding_is_the_default_one() {
        let src = "let a: Nat = 18446744073709551615; a + 1";
        let (_, typed, _) = run_on("encoding-typed", src, on(DEFAULT_ENCODING));
        let (_, omitted, _) = run_on("encoding-omitted", src, MachineRequest::default());
        assert!(typed.contains("exceeded the widest tape field"), "{typed}");
        assert_eq!(omitted, typed);
    }

    /// Every kind of machine meets the same cap on a program that faults, and says so in the same words, as a
    /// symbolic machine's file does.
    #[test]
    fn a_capped_run_says_the_same_of_every_kind_of_machine_and_of_a_symbolic_file() {
        let want = "error: the machine did not halt within 5000000 steps or 5000000 tape cells (`TM_DEFAULT_CAPS`)\n";
        for &kind in MachineKind::ALL {
            let (out, err, outcome) = run_on(&format!("capped-{}", kind.name()), "10 / 0", on(kind));
            assert_eq!((out.as_str(), err.as_str()), ("", want), "{kind:?}");
            assert!(matches!(outcome, Outcome::ProgramFailed), "{kind:?}");
        }
        let text = include_str!("../tests/cmd/run_symbolic_file.in/p.tm").replace("goto halt", "goto pc3");
        let (out, err, outcome) = run_case("capped-symbolic-file", "p.tm", &text, None);
        assert_eq!((out.as_str(), err.as_str()), ("", want));
        assert!(matches!(outcome, Outcome::ProgramFailed));
    }

    /// `--reg-tapes` reaches the lowering: a count `clap` would have refused comes back as the lowering's refusal.
    #[test]
    fn the_register_tape_count_reaches_the_lowering() {
        let machine = MachineRequest { encoding: Some(MachineKind::Symbolic), reg_tapes: Some(RegTapes::Count(59)) };
        let (out, err, outcome) = run_on("reg-tapes-59", "1 + 2", machine);
        assert_eq!(out, "");
        let refused = redextape_core::tm::symbolic::RegTapesError::OutOfRange { asked: 59 };
        assert_eq!(err, format!("error: {refused}\n"));
        assert!(matches!(outcome, Outcome::ToolFailed));
    }

    /// A `--reg-tapes` with no `--encoding` is refused for the default encoding, which has no such tapes.
    #[test]
    fn register_tapes_are_refused_under_the_default_encoding() {
        let machine = MachineRequest { encoding: None, reg_tapes: Some(RegTapes::Auto) };
        let (out, err, outcome) = run_on("reg-tapes-default", "1 + 2", machine);
        assert_eq!((out.as_str(), err.as_str()), ("", "error: `--reg-tapes` applies to `--encoding symbolic` only\n"));
        assert!(matches!(outcome, Outcome::ToolFailed));
    }

    /// `1 + true` does not typecheck and is no machine or listing, so an answer about the flag shows that it is
    /// refused before the text is read as either.
    #[test]
    fn a_flag_is_refused_by_name_where_nothing_takes_it() {
        const ON_TM: &str = "does not apply to a `.tm` file, which is already a machine";
        const ON_RXM: &str = "does not apply to a `.rxm` file, which is already a program";
        const NATIVE: Option<Backend> = Some(Backend::Native);
        for (filename, backend, flag, refusal) in [
            ("p.rxt", NATIVE, "--reg-tapes=auto", "`--reg-tapes` applies to `--backend tm` only".to_owned()),
            ("p.tm", None, "--cranelift-opt=speed", format!("`--cranelift-opt` {ON_TM}")),
            ("p.rxm", None, "--cranelift-opt=speed", format!("`--cranelift-opt` {ON_RXM}")),
            ("p.tm", None, "--codegen=cranelift", format!("`--codegen` {ON_TM}")),
            (
                "p.rxt",
                NATIVE,
                "--no-opt=live-frames",
                "`--no-opt live-frames` is a pass for the Turing machine alone, so `--backend native` does not take it"
                    .to_owned(),
            ),
        ] {
            let (out, err, outcome) = run_case_with("flag-off-target", filename, "1 + true", backend, typed(flag));
            assert_eq!((out, err), (String::new(), format!("error: {refusal}\n")), "{filename} {flag}");
            assert!(matches!(outcome, Outcome::ToolFailed), "{filename} {flag}: {refusal}");
        }
    }

    #[test]
    fn a_header_less_tm_cannot_be_run_and_says_why() {
        // `print_tm_mapped` (no header) records the transition function and start state and no tapes.
        let text = "tapes 1\nstart s\n\nstate s: accept\n";
        let (out, err, outcome) = run_case("headerless", "m.tm", text, None);
        assert_eq!(out, "");
        assert!(err.contains("header"), "the message must name the missing header, got: {err}");
        assert!(matches!(outcome, Outcome::ToolFailed));
    }

    #[test]
    fn an_rxm_artifact_runs_and_prints_its_value() {
        let (out, err, outcome) = run_case("rxm-ok", "p.rxm", "result Nat\n\n    li\trr, #7\n    halt\n", None);
        assert!(err.is_empty(), "no stderr: {err}");
        assert!(matches!(outcome, Outcome::Ran));
        assert_eq!(out.trim(), "7");
    }

    #[test]
    fn a_header_less_rxm_artifact_is_refused_before_it_runs() {
        let (out, err, outcome) = run_case("rxm-nohdr", "p.rxm", "    li\trr, #7\n    halt\n", None);
        assert!(out.is_empty(), "nothing is printed: {out}");
        assert!(matches!(outcome, Outcome::ToolFailed), "exit 2 — the tool cannot answer");
        assert!(err.contains("result"), "the message names what is missing: {err}");
        assert!(err.contains("emit --lang rxm"), "and how to get one: {err}");
    }

    /// **EVERY VALUE, `reference` INCLUDED, ON BOTH ARTIFACT FORMS.** A default on the flag would make
    /// a typed `--backend reference` indistinguishable from an omitted one, so it would run at exit 0,
    /// and a test that passed only `lambda` would assert a third of what its name claims. The same
    /// files run with the flag omitted, so the refusal is the flag's and not the file's.
    #[test]
    fn backend_does_not_apply_to_an_artifact_whatever_its_value() {
        let tm = include_str!("../../redextape-core/tests/fixtures/list_1_2.tm");
        let rxm = "result Nat\n\n    li\trr, #7\n    halt\n";
        for (filename, src) in [("m.tm", tm), ("p.rxm", rxm)] {
            for backend in [Backend::Reference, Backend::Lambda, Backend::Tm, Backend::Native] {
                let (out, err, outcome) =
                    run_case(&format!("backend-on-{filename}-{backend:?}"), filename, src, Some(backend));
                assert_eq!(out, "", "{filename} {backend:?} must print no value");
                assert!(err.contains("`--backend` does not apply"), "{filename} {backend:?} got: {err}");
                assert!(matches!(outcome, Outcome::ToolFailed), "{filename} {backend:?} must be ToolFailed");
            }
            let (_, err, outcome) = run_case(&format!("no-backend-on-{filename}"), filename, src, None);
            assert!(matches!(outcome, Outcome::Ran), "{filename} runs with the flag omitted: {err}");
        }
    }

    /// A `.rxm` run that stops short of `halt` holds no answer, whatever its header says, so neither stop reaches
    /// the decode: a fault and a cap are both the program's, exit 1, and each message names its own stop.
    #[test]
    fn a_faulting_rxm_artifact_is_the_programs_fault_and_names_the_fault() {
        let (out, err, outcome) =
            run_case("rxm-fault", "p.rxm", "result Nat\n\n    nil\tr0\n    head\trr, r0\n    halt\n", None);
        assert_eq!(out, "", "a faulted run prints no value");
        assert!(err.contains("faulted: head of empty list"), "the message names the fault, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "a faulted run is the program's fault");
    }

    /// A zero divisor in a `.rxm` file faults as `head` of nil does: exit 1, naming its text.
    #[test]
    fn a_zero_divisor_in_an_rxm_artifact_is_the_programs_fault_and_names_it() {
        for (mnemonic, text) in [("div", "division by zero"), ("mod", "remainder by zero")] {
            let src = format!("result Nat\n\n    li\tr0, #7\n    li\tr1, #0\n    {mnemonic}\trr, r0, r1\n    halt\n");
            let (out, err, outcome) = run_case(&format!("rxm-{mnemonic}-zero"), "p.rxm", &src, None);
            assert_eq!(out, "", "{mnemonic}: a faulted run prints no value");
            assert!(err.contains(&format!("faulted: {text}")), "{mnemonic}: the message names the fault, got: {err}");
            assert!(matches!(outcome, Outcome::ProgramFailed), "{mnemonic}: a faulted run is the program's fault");
        }
    }

    /// A `fail` in a `.rxm` file faults with its text, read back whole though it holds a `,` and a `;`:
    /// exit 1, naming it.
    #[test]
    fn a_fail_in_an_rxm_artifact_is_the_programs_fault_and_says_its_text() {
        let src = "result Nat\n\n    li\trr, #1\n    fail\t\"boom, again; \\\"really\\\"\"\t; why\n    halt\n";
        let (out, err, outcome) = run_case("rxm-fail", "p.rxm", src, None);
        assert_eq!(out, "", "a faulted run prints no value");
        assert!(err.contains("faulted: boom, again; \"really\"\n"), "the message is the text, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "a faulted run is the program's fault");
    }

    #[test]
    fn a_capped_rxm_artifact_is_the_programs_fault_not_a_decode_failure() {
        let (out, err, outcome) = run_case("rxm-hitcap", "p.rxm", "result Nat\n\nl:\n    jmp\tl\n", None);
        assert_eq!(out, "", "a capped run prints no value");
        assert!(err.contains("did not halt within the default step, stack or heap budget"), "got: {err}");
        assert!(!err.contains("faulted") && !err.contains("decode"), "the cap alone is named, got: {err}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "a capped run is the program's fault");
    }

    #[test]
    fn an_invalid_rxm_artifact_reports_validation_rather_than_running() {
        let (_, err, outcome) = run_case("rxm-bad", "p.rxm", "result Nat\n\n    jmp\tnowhere\n", None);
        assert!(matches!(outcome, Outcome::ProgramFailed), "the FILE is at fault: exit 1");
        assert!(err.contains("nowhere"), "the message names the undefined label: {err}");
    }

    // ---- `DecodeFailure`'s two causes, on both artifact forms (four cases) ----
    //
    // `Mismatch` (the file's fault, exit 1) and `BudgetExhausted` (the tool's limit, exit 2) are two
    // different causes. These four tests pin the SYMMETRIC behaviour: both runners give the same cause
    // the same exit code and an honest message.

    /// MISMATCH, `.rxm` form. `result Bool` over a machine that leaves `rr = 7` (not `0`/`1`) is a
    /// header that lies about its own program: the FILE's fault, exit 1.
    #[test]
    fn an_rxm_artifact_with_a_lying_header_is_the_files_fault() {
        let (out, err, outcome) =
            run_case("rxm-lying-header", "p.rxm", "result Bool\n\n    li\trr, #7\n    halt\n", None);
        assert!(out.is_empty(), "a mismatched decode must print no value: {out}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "the file's fault: exit 1");
        assert!(err.contains("does not decode"), "{err}");
        assert!(err.contains("file is inconsistent"), "the message must blame the file, got: {err}");
        assert!(
            err.contains("as `Bool`"),
            "the interpolated result_ty parameter must actually reach the message, got: {err}"
        );
    }

    /// BUDGET, `.rxm` form — calls `report_rxm_decode` directly rather than driving a real decode past
    /// `MAX_DECODE_NODES`. **Why this test does not pay for a real decode:** the `(pointer, type)` memo
    /// collapses a heap of `n` cells sharing one spine across two nesting levels to linear regardless
    /// of the order the outer spine's heads arrive in — both PASS 1 and PASS 2 stop at a memo hit
    /// mid-spine, not only at nil (see `decode_word_ty`'s doc on `budget`), so neither the favorable
    /// (longest-suffix-first, `tails`-shaped) order nor the adversarial (increasing) order reaches the
    /// budget cheaply — see `a_nested_type_over_a_shared_spine_decodes_instead_of_refusing`'s own doc,
    /// which pins both. Reaching `MAX_DECODE_NODES` instead needs sharing spread ACROSS all
    /// `MAX_TY_DEPTH` nesting depths, which takes roughly 312,000 heap cells. Running out of nodes
    /// means `spend` ran `MAX_DECODE_NODES` = 20,000,000 times, so ~20,000,000 live `Value` nodes
    /// exist at the moment of refusal regardless of how few heap cells built them — that memory cost is
    /// inherent to reaching this limit, not a property of any fixture's cell count, so shrinking the
    /// CELL COUNT would not shrink it.
    ///
    /// **What this costs:** the end-to-end path — a real file whose decode actually exhausts
    /// `MAX_DECODE_NODES` — is exercised nowhere in CI. This test pins only the mapping from
    /// `DecodeFailure::BudgetExhausted` to this message and to `Outcome::ToolFailed`. The limits on
    /// depth and types answer the same error for a small file, and `tests/roundtrip.rs` drives those.
    #[test]
    fn an_rxm_artifact_that_exhausts_the_decode_budget_is_the_tools_limit() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = report_rxm_decode(
            Err(redextape_core::tm::DecodeFailure::BudgetExhausted),
            "p.rxm",
            &redextape_core::ty::Ty::List(Box::new(redextape_core::ty::Ty::Nat)),
            &mut out,
            &mut err,
        )
        .unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(out.is_empty(), "a budget-exhausted decode must print no value");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        assert_eq!(
            err,
            format!(
                "error: `p.rxm` ran and computed a result, but it or its type is too large or too deep to decode\n  \
                 {DECODE_LIMITS} the file's\n"
            ),
            "the message must be this SITE's own wording, not merged with the `.tm` site's"
        );
        assert!(!err.contains("List<Nat>"), "the message must not blame the type, got: {err}");
    }

    /// A value can be SMALL in memory (65 allocations) and logically enormous (2^64 nodes) once the
    /// decoder memoizes, and `format_value_capped` at `usize::MAX` would not return on it — see `MAX_PRINT_NODES`'s
    /// doc. `report_rxm_decode` must refuse at `MAX_PRINT_NODES` rather than print at `usize::MAX`,
    /// so this passes the fixture straight to `Ok(v)` and asserts the tool's-limit exit path, exactly as
    /// the `BudgetExhausted` sibling test above does for the decode side of the same guard.
    #[test]
    fn an_rxm_artifact_whose_value_is_too_large_to_print_is_the_tools_limit() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = report_rxm_decode(
            Ok(tiny_but_logically_enormous_dag()),
            "p.rxm",
            &redextape_core::ty::Ty::List(Box::new(redextape_core::ty::Ty::Nat)),
            &mut out,
            &mut err,
        )
        .unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(out.is_empty(), "a too-large-to-print value must print no output");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        assert!(
            err.ends_with(&format!(" decoded to a value, {PRINT_SIZE} the file's\n")),
            "the message must name size alone, got: {err}"
        );
        assert!(!err.contains("List<Nat>"), "the message must not blame the type, got: {err}");
    }

    /// MISMATCH, `.tm` form. Exercises the `Ty::Bool` mismatch arm specifically (word `7` is not
    /// `0`/`1`) with a full `tapes 5` layout — unlike
    /// `tapes_that_contradict_the_headers_own_result_type_are_the_files_fault` above, whose `slots 0`
    /// makes `read_result` itself fail (a missing REG field) rather than reaching `Ty::Bool`'s own
    /// mismatch check.
    #[test]
    fn a_tm_artifact_with_a_lying_bool_header_is_the_files_fault() {
        let text = "tapes 5\nstart s\nversion 1\nencoding unary\nwidth 4\nslots 1\nresult Bool\n\
                     tape 0 #1111111#\n\nstate s: accept\n";
        let (out, err, outcome) = run_case("tm-lying-bool", "m.tm", text, None);
        assert!(out.is_empty(), "a mismatched decode must print no value: {out}");
        assert!(matches!(outcome, Outcome::ProgramFailed), "the file's fault: exit 1");
        assert!(err.contains("its header declares"), "the message must blame the file, got: {err}");
        assert!(
            err.contains("as `Bool`"),
            "the interpolated result_ty parameter must actually reach the message, got: {err}"
        );
    }

    /// BUDGET, `.tm` form — the `.tm` sibling of the `.rxm` case above: calls `report_tm_decode`
    /// directly with `Err(DecodeFailure::BudgetExhausted)` rather than driving a real decode past
    /// `MAX_DECODE_NODES`. See that test's doc for why: the memo collapses a spine reached from any
    /// suffix, regardless of order, so running out of nodes needs sharing spread across all
    /// `MAX_TY_DEPTH` depths instead — roughly 312,000 heap cells — and means ~20,000,000 live `Value`
    /// nodes exist at that moment, however few heap cells built them.
    ///
    /// **What this costs:** as with the `.rxm` case, the end-to-end path — a real `.tm` file whose
    /// decode actually exhausts `MAX_DECODE_NODES` — is exercised nowhere in CI. This test pins only
    /// the mapping from `DecodeFailure::BudgetExhausted` to this message and to `Outcome::ToolFailed`,
    /// not the threshold itself. `tests/roundtrip.rs` drives the limits on types.
    #[test]
    fn a_tm_artifact_that_exhausts_the_decode_budget_is_the_tools_limit() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = report_tm_decode(
            Err(redextape_core::tm::DecodeFailure::BudgetExhausted),
            "m.tm",
            &redextape_core::ty::Ty::List(Box::new(redextape_core::ty::Ty::Nat)),
            &mut out,
            &mut err,
        )
        .unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(out.is_empty(), "a budget-exhausted decode must print no value");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        assert_eq!(
            err,
            format!(
                "error: `m.tm`'s tapes hold a result, but it or its type is too large or too deep to decode\n  \
                 {DECODE_LIMITS} the file's\n"
            ),
            "the message must be this SITE's own wording, not merged with the `.rxm` site's"
        );
        assert!(!err.contains("List<Nat>"), "the message must not blame the type, got: {err}");
    }

    /// The `.tm` sibling of `an_rxm_artifact_whose_value_is_too_large_to_print_is_the_tools_limit`
    /// above — see that test's doc.
    #[test]
    fn a_tm_artifact_whose_value_is_too_large_to_print_is_the_tools_limit() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = report_tm_decode(
            Ok(tiny_but_logically_enormous_dag()),
            "m.tm",
            &redextape_core::ty::Ty::List(Box::new(redextape_core::ty::Ty::Nat)),
            &mut out,
            &mut err,
        )
        .unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(out.is_empty(), "a too-large-to-print value must print no output");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        assert!(
            err.ends_with(&format!(" decoded to a value, {PRINT_SIZE} the file's\n")),
            "the message must name size alone, got: {err}"
        );
        assert!(!err.contains("List<Nat>"), "the message must not blame the type, got: {err}");
    }

    // ---- The capped print at `run_reference`, `run_lambda_backend`, `run_tm_backend` and
    // `run_native_backend` — see `print_reference_value`, `print_lambda_value` and `print_decoded_value`'s own
    // docs for the evidence behind capping each. Each test below drives the seam function directly with the same
    // 65-allocation/2^64-logical-node fixture the two artifact-seam tests above use, handing it straight
    // to `Ok`/`Some` rather than producing it by evaluating source.

    /// `run_reference` sibling of `an_rxm_artifact_whose_value_is_too_large_to_print_is_the_tools_limit`
    /// above. Of the three capped sites, this is the one PROVEN reachable — see
    /// `print_reference_value`'s doc: `Backend::Reference` is `#[default]`, so a program building this
    /// shape needs no flag at all, and hits this exact refusal rather than hanging.
    #[test]
    fn a_reference_run_whose_value_is_too_large_to_print_is_the_tools_limit() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = print_reference_value(
            Language::Redextape,
            &tiny_but_logically_enormous_dag(),
            &Ty::Var(0),
            "p.rxt",
            &mut out,
            &mut err,
        )
        .unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(out.is_empty(), "a too-large-to-print value must print no output");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        assert!(
            err.ends_with(&format!(" computed a value, {PRINT_LIMITS} the program's\n")),
            "the message must name every cause and limit, got: {err}"
        );
    }

    /// `run_lambda_backend` sibling of the test above. See `print_lambda_value`'s doc: this site is
    /// capped precautionarily, because no bound on a lambda normal form's decoded logical size has
    /// been established — not because a program reaching this refusal via `--backend lambda` is known.
    #[test]
    fn a_lambda_run_whose_value_is_too_large_to_print_is_the_tools_limit() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = print_lambda_value(
            Language::Redextape,
            &tiny_but_logically_enormous_dag(),
            &Ty::Var(0),
            "p.rxt",
            &mut out,
            &mut err,
        )
        .unwrap();
        let err = String::from_utf8(err).unwrap();
        assert!(out.is_empty(), "a too-large-to-print value must print no output");
        assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
        assert!(
            err.ends_with(&format!(" to a value, {PRINT_SIZE} the program's\n")),
            "the message must name size alone, got: {err}"
        );
    }

    /// `run_tm_backend` and `run_native_backend` sibling of the test above. See `print_decoded_value`'s doc: both
    /// decode with the same memoized `decode_word_ty` the `.tm` artifact seam above already caps, so this site is
    /// capped on that shared mechanism rather than on a derivation that either backend itself reaches the cap.
    #[test]
    fn a_tm_or_native_run_whose_value_is_too_large_to_print_is_the_tools_limit() {
        for backend in ["tm", "native"] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let outcome = print_decoded_value(
                backend,
                Language::Redextape,
                &tiny_but_logically_enormous_dag(),
                &Ty::Var(0),
                "p.rxt",
                &mut out,
                &mut err,
            )
            .unwrap();
            let err = String::from_utf8(err).unwrap();
            assert!(out.is_empty(), "a too-large-to-print value must print no output");
            assert!(matches!(outcome, Outcome::ToolFailed), "the tool's limit, not the program's: exit 2");
            assert_eq!(
                err,
                format!("error: `--backend {backend}` decoded `p.rxt` to a value, {PRINT_SIZE} the program's\n"),
                "the message must name the backend, and size alone"
            );
        }
    }
}
