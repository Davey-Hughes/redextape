//! The Session, and with `tm_leg.rs`, which holds its TM leg, every decision in this crate.
//!
//! NOTHING HERE IS `#[wasm_bindgen]`, AND THAT IS THE POINT. `lib.rs` is the shell that JavaScript
//! sees; this module is ordinary Rust that `cargo test` compiles natively. `wasm-bindgen-test` runs in
//! a browser while `cargo llvm-cov` instruments the native build, so any logic living in the shell is
//! uncovered by construction and drags the workspace's coverage down with it.

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::rc::Rc;

use redextape_core::core::NodeId;
use redextape_core::flags::{self, FieldWidth, FlagError, View, ViewFlags};
use redextape_core::lambda::{self, LambdaTerm, LowerError};
use redextape_core::language::{Language, Options, ParseFor};
use redextape_core::sourcemap::{Prepared, SourceMap, TmMap, build_symbolic_tm_map, build_tm_map, rxm_owners};
use redextape_core::tm::rxm::{Program, RxmOutcome};
use redextape_core::tm::symbolic::{self, RegTapes};
use redextape_core::tm::{self, EncodingKind, Lowered, MachineKind, OptConfig, TmRun};
use redextape_core::trace::{self, LambdaCheckpoints, LambdaCursor, RxmCursor};
use redextape_core::viewmodel::{
    LambdaState, LambdaTree, LinkIndex, RxmProgram, RxmState, RxmWindow, TmProgram, TmState, TreeAnswer, cells_light,
    encode_rxm_owners, encode_tm_owners,
};
use redextape_core::{Diagnostic, Severity, Span, lints, typeck};
use redextape_wire::{
    Decoded, LambdaStatus, RunStatus, RxmStatus, TmStatus, decoded_of, decoded_or_undecodable, rxm_fault,
};

use crate::tm_leg::{CharLeg, FieldFrom, RunEnd, SymbolicLeg, TmLeg};

/// The deepest term any print through the session may walk — the two big-budget prints
/// (`lambda_state`, `link_index`) and the per-frame `lambdaState(FRAME_BYTES)` path alike.
///
/// **1,000, BELOW A MEASURED STEADY-STATE CEILING THAT LIES SOMEWHERE IN [1400, 1497).** That
/// ceiling is the term depth at which a Web Worker's V8 call stack dies mid-print ONCE THE WORKER
/// HAS ALREADY PRINTED A DEEP TERM BEFORE. A worker's ceiling is not fixed: it drops after the first
/// deep print. 1,497 and 1,400 are the endpoints actually sampled — nothing between them was tested,
/// so no single number inside [1400, 1497) is itself a measured ceiling, only the bracket is. That
/// bracket is what governs an app a user keeps typing into.
///
/// **THE DEGRADATION DOES NOT ERODE BELOW 1,400 WITHIN 60 PRINTS, AND THAT IS WHAT MAKES A CAP A REAL
/// FIX RATHER THAN A SMALLER GUESS.** The data tops out at 60 repeated prints in one worker — not
/// enough to tell "falls once then holds" apart from "asymptotes somewhere above 1,400", and not a
/// worker's lifetime — a user typing for an hour issues far more than 60 prints. A cap set below 1,400
/// is a margin good for at least the 60 prints measured, not one stated to be good for the life of
/// the worker.
///
/// **IT IS NOT `MAX_TERM_DEPTH`.** That constant is 3,000 and bounds the REDUCER against a native
/// 8 MiB stack, and 3,000 sits above every browser ceiling measured — a printer guard at 3,000 would
/// fire at 3,000 frames, which is already past the cliff.
///
/// **IT DOES NOT LIVE BESIDE `LAMBDA_BYTE_BUDGET` in `web/src/protocol.ts`, deliberately.** A byte
/// budget is renderer taste — how much text a pane will hold — and getting it wrong makes a pane
/// ugly. This is a fact about an engine call stack no module can size, and getting it wrong poisons
/// the wasm module. A number a UI author can adjust without a browser measurement is a number that
/// drifts back over the cliff.
///
/// **NO `cfg`.** This crate builds `rlib` as well as `cdylib` so `session.rs` compiles natively for
/// tests, so this is the wasm boundary's policy on whichever target the test runs — and the native
/// tests then exercise the same number the browser does.
pub const MAX_PRINT_DEPTH: u32 = 1_000;

/// Why the TM leg is absent. `TmRun` already distinguishes these and the UI must not flatten them:
/// `TooLarge` means lowering REFUSED and the program never ran a step; `Overflow` means a number the machine
/// stores does not fit the encoding at any width up to the ceiling; `Lower` means it could not be lowered at all, and
/// holds the reason `tm_status` gives, `tm_decline_reason`'s.
/// `HitCap` is deliberately NOT here — a run that started and ran out of budget produces a working
/// cursor, which is what `raise_cap` exists for.
///
/// `Overflow` IS AUTO-FIT'S ONLY. A pinned width that a number outgrows keeps its leg, which halts in its overflow
/// guard: watching a value run out of bits is what pinning is for. So does the symbolic machine, which has no width.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TmDecline {
    TooLarge,
    Overflow,
    Lower(String),
}

/// A method reached a leg that is not there, or a tape that is not there.
///
/// A TYPE RATHER THAN A `String`, because the shell has to tell these apart from each other and from
/// any other failure, and matching on message text is how that stops working. `Display` is the only
/// place a message is produced, so there is exactly one wording per case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionError {
    /// A λ-leg method on a session whose λ backend declined. `lambda_status()` says why.
    LambdaAbsent,
    /// A TM-leg method on a session whose TM backend declined. `tm_status()` says why.
    TmAbsent,
    /// An rxm-leg method on a session whose program did not lower to rxm. `rxm_status()` says why.
    RxmAbsent,
    /// A TM-leg method on a key no TM leg is under: never ensured, dropped since, or another leg's. The program may
    /// well have a machine, so this names the key rather than send the caller to a status that says nothing is wrong.
    NoTmLeg(String),
    /// `NoTmLeg` for an rxm-leg method.
    NoRxmLeg(String),
    /// `tape_slice` named a tape the machine does not have.
    NoSuchTape { tape: usize, tapes: usize },
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionError::LambdaAbsent => write!(f, "this program has no λ leg — see lambdaStatus()"),
            SessionError::TmAbsent => write!(f, "this program has no TM leg — see tmStatus()"),
            SessionError::RxmAbsent => write!(f, "this program has no rxm leg — see rxmStatus()"),
            SessionError::NoTmLeg(key) => write!(f, "no TM leg for key {key}"),
            SessionError::NoRxmLeg(key) => write!(f, "no rxm leg for key {key}"),
            SessionError::NoSuchTape { tape, tapes } => {
                write!(f, "no tape {tape}: this machine has {tapes}")
            }
        }
    }
}

/// The result of `Session::compile_at`. `diagnostics` is non-empty for a program the front end objected
/// to; `session` is `None` only when nothing could be built at all.
///
/// A SESSION WITH EVERY LEG DECLINED IS STILL A SESSION. Declining is a backend's answer about a
/// program, not a failure to process it, and the UI's job is to say which backend declined and why.
pub struct Compiled {
    pub diagnostics: Vec<Diagnostic>,
    pub session: Option<Session>,
}

/// Static diagnostics — parse and typecheck — with no backend and no session.
///
/// **SEPARATE FROM `compile` BECAUSE OF WHAT `compile` COSTS.** `compile` lowers every backend, runs
/// the TM to a halt (`run_tm_described_program`), which is 344,999 δ-steps on the `map` demo, and runs the
/// rxm program to its end, which for a program that never halts is the whole five-million-step cap. An editor
/// linting on every keystroke cannot go through that path, and this is the one it goes through
/// instead. `Analysis.core` is dropped: a `Core` has no boundary representation and no consumer here.
pub fn analyze(language: Language, options: Options, src: &str) -> Vec<Diagnostic> {
    redextape_core::analyze_with(language, options, src).diagnostics
}

/// Serializable outcome of `parse_view_flags`. Uses an untagged enum over two structs with `ok`
/// rather than a `Result` so the boundary returns one plain object shape with no `bigint` fields.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub enum ParsedViewFlags {
    Ok(ParsedFlagsOk),
    Err(ParsedFlagsErr),
}

/// The payloads' `ok`, which each type fixes, so that neither can carry the other's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Always<const OK: bool>;

impl<const OK: bool> serde::Serialize for Always<OK> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(OK)
    }
}

/// Successful `parse_view_flags` payload. Every integer is at most `u32` so nothing becomes a JS `bigint`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ParsedFlagsOk {
    pub ok: Always<true>,
    pub key: String,
    pub rxm_key: String,
    pub opt_bits: u16,
    pub encoding: Option<&'static str>,
    pub field_width: Option<u32>,
    pub cranelift: &'static str,
    pub target: &'static str,
}

/// Failed `parse_view_flags` payload carrying `ok: false` beside the flattened error variant.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ParsedFlagsErr {
    pub ok: Always<false>,
    #[serde(flatten)]
    pub error: FlagErrorKind,
}

/// Wire representation of `FlagError`, plus `UnknownView` for an unrecognized view name. `NotWithEncoding`'s
/// `encoding` is `None` for a line that names none.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind")]
pub enum FlagErrorKind {
    TooLong,
    Unknown { token: String },
    MissingValue { flag: &'static str },
    BadValue { flag: &'static str, value: String },
    Repeated { flag: &'static str },
    Conflict { first: &'static str, second: &'static str },
    NotTaken { flag: &'static str, view: &'static str },
    NotWithEncoding { flag: &'static str, encoding: Option<&'static str> },
    UnknownView { view: String },
}

/// `err` with its view or its encoding by name.
fn flag_error_kind(err: FlagError) -> FlagErrorKind {
    match err {
        FlagError::TooLong => FlagErrorKind::TooLong,
        FlagError::Unknown(token) => FlagErrorKind::Unknown { token },
        FlagError::MissingValue(flag) => FlagErrorKind::MissingValue { flag },
        FlagError::BadValue { flag, value } => FlagErrorKind::BadValue { flag, value },
        FlagError::Repeated(flag) => FlagErrorKind::Repeated { flag },
        FlagError::Conflict { first, second } => FlagErrorKind::Conflict { first, second },
        FlagError::NotTaken { flag, view } => FlagErrorKind::NotTaken { flag, view: view.name() },
        FlagError::NotWithEncoding { flag, encoding } => {
            FlagErrorKind::NotWithEncoding { flag, encoding: encoding.map(MachineKind::name) }
        }
    }
}

/// `flags::parse_line`, its refusals as the wire says them.
///
/// # Errors
///
/// What the parser refuses.
fn parse_leg_line(view: View, line: &str) -> Result<ViewFlags, FlagErrorKind> {
    flags::parse_line(view, line).map_err(flag_error_kind)
}

/// Words a `FlagErrorKind` for the shell's thrown `JsValue` errors.
fn format_flag_error(err: &FlagErrorKind) -> String {
    match err {
        FlagErrorKind::TooLong => "flags line is too long".to_owned(),
        FlagErrorKind::Unknown { token } => format!("unknown flag {token:?}"),
        FlagErrorKind::MissingValue { flag } => format!("missing value for {flag}"),
        FlagErrorKind::BadValue { flag, value } => format!("bad value {value:?} for {flag}"),
        FlagErrorKind::Repeated { flag } => format!("flag {flag} repeated"),
        FlagErrorKind::Conflict { first, second } => format!("flags {first} and {second} conflict"),
        FlagErrorKind::NotTaken { flag, view } => format!("flag {flag} is not accepted by view {view:?}"),
        FlagErrorKind::NotWithEncoding { flag, encoding: Some(encoding) } => {
            format!("flag {flag} is not accepted with encoding {encoding:?}")
        }
        FlagErrorKind::NotWithEncoding { flag, encoding: None } => {
            format!("flag {flag} is not accepted without an encoding that takes it")
        }
        FlagErrorKind::UnknownView { view } => format!("unknown view {view:?}"),
    }
}

/// `width` as `ParsedFlagsOk` carries it, `None` for auto and for a view that takes no width.
///
/// # Errors
///
/// `BadValue` for a pinned width past `u32`: dropped to `None` it would read as auto. `flags::parse_line` pins no
/// width outside `FIELD_WIDTHS`, so no line reaches this.
fn wire_width(width: Option<FieldWidth>) -> Result<Option<u32>, FlagError> {
    match width {
        None | Some(FieldWidth::Auto) => Ok(None),
        Some(FieldWidth::Pinned(w)) => {
            u32::try_from(w).map(Some).map_err(|_| FlagError::BadValue { flag: "--field-width", value: w.to_string() })
        }
    }
}

/// Parse a view's flags line into canonical keys and settings, or a structured error without panicking.
pub fn parse_view_flags(view: &str, line: &str) -> ParsedViewFlags {
    let Some(view) = View::parse(view) else {
        return ParsedViewFlags::Err(ParsedFlagsErr {
            ok: Always,
            error: FlagErrorKind::UnknownView { view: view.to_owned() },
        });
    };
    let parsed = parse_leg_line(view, line).and_then(|parsed| {
        Ok(ParsedFlagsOk {
            ok: Always,
            key: parsed.leg_key(view),
            rxm_key: parsed.rxm_key(),
            opt_bits: parsed.opt.bits(),
            encoding: parsed.encoding.map(MachineKind::name),
            field_width: wire_width(parsed.field_width).map_err(flag_error_kind)?,
            cranelift: parsed.cranelift.name(),
            target: parsed.target.name(),
        })
    });
    match parsed {
        Ok(ok) => ParsedViewFlags::Ok(ok),
        Err(err) => ParsedViewFlags::Err(ParsedFlagsErr { ok: Always, error: err }),
    }
}

/// Why `ensure_rxm_for` or `ensure_tm` ensured no leg.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnsureError {
    /// `ensure_rxm_for` was asked for a view no rxm lowering backs: `tm`, whose legs `ensure_tm` ensures, or a name
    /// that is no view's.
    NotOverRxm { view: String },
    /// The flags line was refused.
    Flags(FlagErrorKind),
}

impl From<FlagErrorKind> for EnsureError {
    fn from(e: FlagErrorKind) -> EnsureError {
        EnsureError::Flags(e)
    }
}

impl std::fmt::Display for EnsureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EnsureError::NotOverRxm { view } => write!(f, "ensureRxmFor does not accept view {view:?}"),
            EnsureError::Flags(e) => f.write_str(&format_flag_error(e)),
        }
    }
}

pub struct Session {
    /// The language the program was written in, which every value this session prints is spelled in.
    pub(crate) language: Language,
    /// `Program.curried`: an rxML program parsed curried whose lowering split a function or a call, or
    /// that names a library function such as `List.map`.
    pub(crate) lowered_curried: bool,
    /// KEPT RATHER THAN DROPPED, so `evaluate` needs no second front end and the keyed legs share one
    /// desugar and a lowering per `OptConfig`. A free `evaluate(src)` would re-run parse, typecheck and
    /// desugar — work `compile` has already done — purely to reach a `Core` this struct could have held.
    pub(crate) prepared: Prepared,
    /// The program's top-level type, which BOTH decoders need — `decode_lambda_ty_opaque(nf, &ty)` and
    /// `decode_tape_ty_opaque(&tapes, &ty, enc)`. Decoding is type-directed, so a session that discarded
    /// it could not decode anything.
    pub(crate) ty: redextape_core::ty::Ty,
    pub(crate) lambda: Result<LambdaLeg, LowerError>,
    /// The INITIAL lowered term, kept so `link_index` and `base_link_index` can print step 0 after the
    /// cursor has moved.
    ///
    /// ONE `Rc` BUMP, NOT A COPY. `LambdaTerm` is `Rc`-backed and persistent, so retaining the root
    /// costs a refcount. The alternative is re-lowering inside `base_link_index`, which would do the whole
    /// lowering again on a path the worker calls immediately after compile — and would risk answering
    /// from a lowering that is not the one the cursor is walking.
    ///
    /// `None` exactly when `lambda` is `Err`: a backend that declined produced no term.
    pub(crate) initial_lambda: Option<LambdaTerm>,
    /// Base `SourceMap` carrying only `node_to_source` and `node_to_lambda`, shared across all keyed legs.
    pub(crate) map: SourceMap,
    /// Caps captured at compile time and reused for every TM leg ensured on demand.
    pub(crate) tm_caps: tm::TmCaps,
    /// Caps captured at compile time and reused for every rxm leg ensured on demand.
    pub(crate) rxm_caps: tm::rxm::Caps,
    /// Keyed rxm legs, one entry per distinct `OptConfig` (`flags::rxm_key`).
    pub(crate) rxm_legs: BTreeMap<String, RxmEntry>,
    /// Keyed TM legs, one entry per distinct `(OptConfig, TmMachine)` (`TmMachine::key`).
    pub(crate) tm_legs: BTreeMap<String, TmEntry>,
    /// Default rxm key ensured by `compile_with_caps` for the 0-arg compatibility accessors.
    pub(crate) default_rxm_key: Option<String>,
    /// Default TM key ensured by `compile_with_caps` for the 0-arg compatibility accessors.
    pub(crate) default_tm_key: Option<String>,
}

/// One keyed rxm lowering (or its lowering refusal), its minimal owner map, and its encoded owner column.
pub(crate) struct RxmEntry {
    pub(crate) opt: OptConfig,
    /// Absent ONLY when the lowering fails: a program the TM declines as too large to build or as
    /// overflowing every width still lowered, so it still runs here.
    pub(crate) leg: Result<RxmLeg, tm::LowerError>,
    /// Minimal `SourceMap` holding only `rxm_owner` so `RxmState::window` runs without repeating
    /// `lambda_half` or copying `node_to_source`.
    pub(crate) rxm_map: SourceMap,
    /// Encoded `i32` owner per instruction (`-1` for none), parallel to `RxmProgram::listing`.
    pub(crate) owners: Vec<i32>,
}

/// One keyed TM leg: the flags it was built from, its run's length, the leg and its map.
pub(crate) struct TmEntry {
    pub(crate) opt: OptConfig,
    /// δ-steps the run `ensure_tm_with` performed took. `None` when the lowering refused, at the first width or a
    /// wider one.
    ///
    /// **`Some` HERE DOES NOT MEAN THE LEG IS AVAILABLE.** An auto-fit overflow has a real count, of the attempt that
    /// produced it, and still declines the leg (a pinned width keeps it).
    /// `tm_status` is where that is withheld: a declined leg reports `None` however this field reads,
    /// because a length beside `available: false` describes a run the caller has no cursor to reach.
    pub(crate) total_steps: Option<u64>,
    /// The leg: the projected program AND the cursor that walks it, TRAVELLING TOGETHER IN ONE
    /// `Result` RATHER THAN IN TWO FIELDS.
    ///
    /// **THE PAIRING IS WHAT MAKES A CURSOR WITHOUT ITS PROGRAM UNREPRESENTABLE.** Either kind of leg
    /// derives both from one machine and hands them back as one leg, so that combination is not a
    /// state this code can REACH — only one a `Result` beside an `Option` could SPELL. Spelling it
    /// is not free: a match on both fields needs an arm for the combination that cannot occur,
    /// which cannot be an `unreachable!()` — a panic under wasm aborts the module — so it would
    /// have to fabricate a user-facing status instead: an error message describing a situation no
    /// program can produce, untriggerable and therefore permanently uncovered.
    ///
    /// A second field would also put TWO SOURCES UNDER ONE FACT: availability read off the `Option`
    /// in one place and off the `Result` in another, two encodings of one boolean that only the
    /// constructor keeps in step. One `Result` collapses both costs: the type states what `ensure_tm_with`
    /// always guarantees.
    pub(crate) tm: Result<TmLeg, TmDecline>,
    /// Minimal `SourceMap` holding only `TmMap` fields so `TmProgram::of` and `TmState::window` run
    /// without repeating `lambda_half` or copying `node_to_source`.
    pub(crate) tm_map: SourceMap,
    /// Encoded `i32` owner per state (`-1` for none), parallel to `TmProgram::states`.
    pub(crate) owners: Vec<i32>,
}

/// The widths `compile_at` builds a machine at, narrowest first: core's own pinnable range, so the width box cannot
/// offer a width the encodings refuse.
pub const FIELD_WIDTHS: std::ops::RangeInclusive<usize> = tm::PINNED_FIELD_WIDTHS;

/// The machine and the pinned width that `compile`'s `encoding` and `width` ask for.
///
/// # Errors
///
/// The words `compile` throws, naming what it was sent: an encoding no machine has, a width outside `FIELD_WIDTHS`, or
/// any width beside the symbolic machine, which has no field.
pub fn compile_machine(encoding: &str, width: Option<u32>) -> Result<(MachineKind, Option<usize>), String> {
    let kind = MachineKind::parse(encoding).ok_or_else(|| format!("unknown encoding {encoding:?}"))?;
    let Some(asked) = width else { return Ok((kind, None)) };
    match kind {
        MachineKind::Unary | MachineKind::Binary => {
            let width = usize::try_from(asked).ok().filter(|w| FIELD_WIDTHS.contains(w));
            width.map(|w| (kind, Some(w))).ok_or_else(|| format!("width {asked} is not one of fieldWidths()"))
        }
        MachineKind::Symbolic => Err(format!("width {asked} is not accepted with encoding {encoding:?}")),
    }
}

/// The machine a TM leg runs, laid out as its flags ask: the width of a char machine's fields, or how many tapes the
/// symbolic one keeps its registers on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TmMachine {
    Char(EncodingKind, FieldWidth),
    Symbolic(RegTapes),
}

impl TmMachine {
    /// `kind`'s machine, laid out by whichever of the two settings it has.
    fn new(kind: MachineKind, width: FieldWidth, reg_tapes: RegTapes) -> TmMachine {
        match kind {
            MachineKind::Unary => TmMachine::Char(EncodingKind::Unary, width),
            MachineKind::Binary => TmMachine::Char(EncodingKind::Binary, width),
            MachineKind::Symbolic => TmMachine::Symbolic(reg_tapes),
        }
    }

    fn key(self, opt: OptConfig) -> String {
        match self {
            TmMachine::Char(kind, width) => flags::tm_key(opt, kind, width),
            TmMachine::Symbolic(reg_tapes) => flags::symbolic_tm_key(opt, reg_tapes),
        }
    }
}

/// Wrap a `TmMap` in a `SourceMap` with empty λ, source, and rxm tables so `TmProgram::of` and
/// `TmState::window` read it without rerunning `lambda_half` or duplicating `node_to_source`.
fn source_map_from_tm(tm_map: TmMap) -> SourceMap {
    SourceMap {
        node_to_tm: tm_map.node_to_tm,
        tm_name_to_node: tm_map.tm_name_to_node,
        tm_name_to_instr: tm_map.tm_name_to_instr,
        tm_listing: tm_map.tm_listing,
        tm_labels: tm_map.tm_labels,
        ..SourceMap::default()
    }
}

/// A cached lowering's `Program`, held beside `Prepared` rather than copied out of it: a leg's two cursors, its rewinds
/// and `clif_input_for` all read this one.
#[derive(Clone)]
pub(crate) struct SharedProgram(Rc<Lowered>);

impl SharedProgram {
    fn program(&self) -> &Program {
        &self.0.program
    }
}

impl Borrow<Program> for SharedProgram {
    fn borrow(&self) -> &Program {
        self.program()
    }
}

/// The rxm leg: the listing, the cursor a view records, and how `compile`'s own run of the program ended,
/// TRAVELLING TOGETHER in one `Result`, for the reason `TmEntry`'s `tm` field gives for its parts — a cursor with
/// no listing, or a total with no run behind it, is then a state the type cannot spell.
pub(crate) struct RxmLeg {
    /// Projected once, by `run`, and cloned per `rxm_program` — never printed again.
    program: RxmProgram,
    /// A FRESH cursor, at step 0, over the program `compile`'s run stepped and under the caps it ran with —
    /// `CharLeg::new`'s rule: a cursor budgeted differently from the run whose outcome the session reports
    /// would stop somewhere that outcome never mentions.
    cursor: RxmCursor<SharedProgram>,
    /// Steps `compile`'s run took, as `steps_of` counts them. `RxmStatus::total_steps` says what it means for a capped
    /// run.
    total_steps: u64,
    /// How `compile`'s run ended.
    end: RxmEnd,
    /// The program `cursor` runs and the caps `run` opened it with, kept so that a rewind opens a fresh one under
    /// those caps rather than a raised one's.
    source: SharedProgram,
    caps: tm::rxm::Caps,
}

/// How the run `compile` performed ended: what `rxm_value` answers from, until a raised cap lets the recording
/// cursor get further than that run did.
///
/// **THE HALT KEEPS THE OUTCOME AND NOTHING ELSE.** `RxmCursor::into_outcome` consumes the cursor, keeping the
/// result word and the heap, which is exactly what `tm::decode_rxm_ty_opaque` reads; the rest of the machine is
/// dropped with it rather than held for the session's life.
enum RxmEnd {
    Halted(RxmOutcome),
    /// The instruction that faulted — or the index a fetch past the end tried — and the fault's text.
    Faulted {
        pc: usize,
        why: String,
    },
    /// A cap stopped it, and this is which: `Session::rxm_compile_capped` asks for the step cap, the one a raise
    /// resumes. `RxmLeg::status` reads its cap off the recording cursor instead, which names none until it
    /// reaches the same wall under the same caps.
    Capped(trace::RxmCap),
}

/// The rxm leg's run, its rewind and four of its answers. `Session`'s `rxm_status`, `step_rxm`, `rxm_state`,
/// `rxm_value` and `rewind_rxm` forward to `status`, `step`, `state`, `value` and `rewind`, handing in its
/// `SourceMap` and the program's type. Its `rxm_program` and `raise_rxm_cap` need no method here: each reads the
/// `program` field or raises the `cursor`'s cap directly.
impl RxmLeg {
    /// Run `source`'s program to its end under `caps`, then open the cursor a view records.
    ///
    /// **THE WHOLE RUN HAPPENS HERE, ONCE** (Plan 7 part 5 spec amendment 13): the step total and the value both come
    /// from it, and a program that never halts spends the whole step cap before `compile` returns.
    fn run(source: SharedProgram, caps: tm::rxm::Caps) -> RxmLeg {
        let mut run = RxmCursor::new(source.clone(), caps);
        for _ in run.by_ref() {}
        let total_steps = steps_of(&run);
        let end = match run.status().cloned() {
            Some(trace::RxmStatus::Halted) => RxmEnd::Halted(run.into_outcome()),
            Some(trace::RxmStatus::Faulted(why)) => RxmEnd::Faulted { pc: run.pc(), why },
            Some(trace::RxmStatus::Capped(cap)) => RxmEnd::Capped(cap),
            // `None` cannot be reached: a cursor stops only by latching a status. Not a panic, which aborts a wasm
            // module: the step cap claims no end, and leaves the recording cursor to find one.
            None => RxmEnd::Capped(trace::RxmCap::Steps),
        };
        RxmLeg {
            program: RxmProgram::of(source.program()),
            cursor: RxmCursor::new(source.clone(), caps),
            total_steps,
            end,
            source,
            caps,
        }
    }

    /// `Session::rxm_status` for a leg that is there.
    fn status(&self) -> RxmStatus {
        let (run, cap) = match self.cursor.status() {
            None => (RunStatus::Running, None),
            Some(trace::RxmStatus::Halted | trace::RxmStatus::Faulted(_)) => (RunStatus::Ended, None),
            Some(trace::RxmStatus::Capped(cap)) => (RunStatus::Capped, Some(*cap)),
        };
        // `Session::tm_status`'s rule: past where `compile`'s capped run stopped, to the halt or fault `value` reads
        // or to a later cap, the run has gone as far as the cursor.
        let total_steps = match &self.end {
            RxmEnd::Capped(_) => self.total_steps.max(self.steps()),
            RxmEnd::Halted(_) | RxmEnd::Faulted { .. } => self.total_steps,
        };
        RxmStatus { available: true, reason: String::new(), run: Some(run), cap, total_steps: Some(total_steps) }
    }

    /// Back to step 0 under the caps `run` opened the cursor with.
    fn rewind(&mut self) {
        self.cursor = RxmCursor::new(self.source.clone(), self.caps);
    }

    /// Advance one step; `false` once the run has halted, faulted or been capped.
    ///
    /// **A FAULT IS A STEP OF ITS OWN**, the one call that meets it answering `true`, as the asm leg counts its fault.
    /// The cursor counts no step there, since its instruction never completed, so the step before the fault would
    /// otherwise be the run's last frame, still naming the faulting instruction as next, and a view would have to
    /// replace that frame to show the end, losing what that step wrote. Counting it here and not in the cursor leaves
    /// core's "instructions completed" as every other caller reads it.
    fn step(&mut self) -> bool {
        let running = self.cursor.status().is_none();
        self.cursor.next().is_some() || (running && faulted(&self.cursor))
    }

    /// Steps taken, `step`'s count: `steps_of` the cursor.
    fn steps(&self) -> u64 {
        steps_of(&self.cursor)
    }

    /// The cursor's machine cut to `window`, at `steps`' count; `map` resolves `source_node`. The result's cells only
    /// where `ty` decodes the result to a value `value` prints and holds no function, the one result a view lights
    /// cells for: `ResultCells` and `cells_light` say why.
    fn state(&self, map: &SourceMap, window: RxmWindow, ty: &redextape_core::ty::Ty, language: Language) -> RxmState {
        let at = |window| RxmState { step: self.steps(), ..RxmState::window(&self.cursor, Some(map), window) };
        let state = at(window);
        // Only the halt's frame names result cells, so only it pays for `value`'s decode and capped print.
        if state.result.is_none() || (cells_light(ty) && matches!(self.value(ty, language), Decoded::Value { .. })) {
            return state;
        }
        RxmState { result: None, ..at(RxmWindow { result: 0, ..window }) }
    }

    /// The run's answer: `rr` decoded by `ty` from the leg's own run, or from the cursor once a raised cap has
    /// carried it further — `Session::rxm_value` says why in that order.
    fn value(&self, ty: &redextape_core::ty::Ty, language: Language) -> Decoded {
        let decode = |outcome: &RxmOutcome| decoded_or_undecodable(tm::decode_rxm_ty_opaque(outcome, ty), ty, language);
        match &self.end {
            RxmEnd::Halted(outcome) => decode(outcome),
            RxmEnd::Faulted { pc, why } => rxm_fault(*pc, why),
            RxmEnd::Capped(_) => match self.cursor.status() {
                Some(trace::RxmStatus::Halted) => {
                    decode(&RxmOutcome { result: self.cursor.rr(), heap: self.cursor.heap().to_vec() })
                }
                Some(trace::RxmStatus::Faulted(why)) => rxm_fault(self.cursor.pc(), why),
                None | Some(trace::RxmStatus::Capped(_)) => Decoded::Unfinished,
            },
        }
    }
}

/// Whether `c` has met a fault, the step `RxmLeg::step` counts that the cursor does not.
fn faulted(c: &RxmCursor<SharedProgram>) -> bool {
    matches!(c.status(), Some(trace::RxmStatus::Faulted(_)))
}

/// Steps `c` has taken as the rxm leg counts them: the instructions it completed, and its fault if it has met one.
/// `compile`'s run and the recording cursor both count this way, so a recording ends on the step its total names.
fn steps_of(c: &RxmCursor<SharedProgram>) -> u64 {
    c.steps_taken() + u64::from(faulted(c))
}

/// What `rxm_status().reason` says for each way `tm::lower_program` refuses a program. One arm per variant,
/// so a third refusal is a compile error here rather than a blank reason. `TooDeep`'s is the error's own
/// sentence, which names the rxm lowering and its limit, so the page and the command line give the same one.
fn rxm_decline_reason(e: &tm::LowerError) -> String {
    match e {
        tm::LowerError::Unsupported { what, .. } => format!("the rxm backend does not support {what}"),
        tm::LowerError::TooDeep { .. } => e.to_string(),
    }
}

/// What `tm_status().reason` says for each way `tm::lower_program` refuses a program, `rxm_decline_reason`'s twin.
/// `Unsupported` names only the construct, so the reason first says the program could not be lowered; `TooDeep`'s
/// sentence names the program itself, so it stands alone, as on the rxm leg, rather than say "the program" twice.
fn tm_decline_reason(e: &tm::LowerError) -> String {
    match e {
        tm::LowerError::Unsupported { what, .. } => format!("the program could not be lowered: {what}"),
        tm::LowerError::TooDeep { .. } => e.to_string(),
    }
}

/// What the CLIF, LLVM and machine code packages build a leg from: the program the rxm cursor runs, its type, which
/// its end value is decoded by, the caps `compile` ran it under, and the source language its end value prints in.
/// Borrowed, because it exists only to be serialised on its way to another wasm module, where `redextape-clif`,
/// `redextape-llvm` and `redextape-mc` each read these fields back by name.
#[derive(serde::Serialize)]
pub struct ClifInputRef<'a> {
    pub program: &'a Program,
    pub ty: &'a redextape_core::ty::Ty,
    pub caps: tm::rxm::Caps,
    pub language: Language,
}

/// How many β-steps apart the λ leg's checkpoints sit: a tree for any past step is rebuilt by replaying
/// at most this many minus one. §4.2 of `docs/superpowers/specs/2026-09-23-plan7-part4-views-design.md`: a
/// whole `fact(4)` run re-reduces in about 13 ms natively, so 255 steps of it cost well under a millisecond.
pub const LAMBDA_CHECKPOINT_EVERY: u64 = 256;

/// A λ cursor and the checkpoints that let a past step be rebuilt, TRAVELLING TOGETHER, for the reason
/// `TmEntry`'s `tm` field gives for pairing a cursor with its program: a cursor that moved without its
/// checkpoints seeing it would rebuild past steps from a history it never had. `step` is the one method
/// that advances the cursor, and it shows every step to the checkpoints; `run_lambda_cursor` advances
/// through it.
///
/// **THE TYPE DOES NOT ENFORCE THAT ALONE.** `cursor` is `pub(crate)` so the session can read it and
/// raise its cap, which moves nothing, and a `next()` called on it directly would advance it unseen.
/// Nothing in the crate makes that call; the pairing holds because every advance goes through `step`.
pub(crate) struct LambdaLeg {
    pub(crate) cursor: LambdaCursor,
    marks: LambdaCheckpoints,
}

/// A tree for the step a caller asked for, and the step it actually is.
///
/// **`step` IS AN ANSWER, NOT AN ECHO.** A request past the live cursor is clamped to where the run
/// has reached, and one after step 0 and before the checkpoints' `floor()` up to it, and the reply says
/// so, so a view never draws one step's tree under another's number.
#[derive(Debug)]
pub struct TreeAt {
    pub step: u64,
    pub answer: TreeAnswer,
}

impl LambdaLeg {
    pub(crate) fn new(term: &LambdaTerm, cap: u64) -> LambdaLeg {
        let cursor = LambdaCursor::new(term, cap);
        let marks = LambdaCheckpoints::new(&cursor, LAMBDA_CHECKPOINT_EVERY);
        LambdaLeg { cursor, marks }
    }

    /// Back to the first step this leg holds, under the cap it began with, with the later checkpoints dropped.
    pub(crate) fn rewind(&mut self) {
        // `None` is unreachable, since `new` saves a first checkpoint, and would leave the cursor where it is.
        if let Some(c) = self.marks.rewind() {
            self.cursor = c;
        }
    }

    /// Forget the checkpoints no tree from `step` on needs.
    pub(crate) fn forget_before(&mut self, step: u64) {
        self.marks.forget_before(step);
    }

    /// Advance one β-step; `false` once the run has ended.
    pub(crate) fn step(&mut self) -> bool {
        let stepped = self.cursor.next().is_some();
        if stepped {
            self.marks.observe(&self.cursor);
        }
        stepped
    }

    /// The tree at `step`, clamped to the live cursor, and a step after 0 clamped up to the checkpoints'
    /// floor, so no answer replays from step 0 past what `forget_before` dropped, which on a long run
    /// would hold the worker. `links` is consulted only at step 0, where `node_to_lambda`'s paths are
    /// coordinates into the term being built.
    pub(crate) fn tree(&self, step: u64, node_budget: usize, links: &BTreeMap<NodeId, lambda::Path>) -> TreeAt {
        let live = self.cursor.steps_taken();
        let wanted = if step == 0 { 0 } else { step.max(self.marks.floor()).min(live) };
        // `at` rebuilds any step up to `live`, so its `None` is unreachable here; the live cursor is
        // the honest fallback, because `TreeAt` reports the step it answers rather than the one asked.
        let cursor = if wanted == live { None } else { self.marks.at(wanted) };
        let c = cursor.as_ref().unwrap_or(&self.cursor);
        let empty = BTreeMap::new();
        let links = if c.steps_taken() == 0 { links } else { &empty };
        TreeAt { step: c.steps_taken(), answer: LambdaTree::build(c.term(), c.last_redex(), links, node_budget) }
    }
}

/// Where a λ cursor's run stands, as the four-state `RunStatus` a renderer switches on.
///
/// **THE ONE PLACE THIS MAPPING LIVES**, because `lambda_status` and `run_lambda` both answer it, and
/// a second copy of the mapping is a second chance to get it wrong. The wrong way is specific and known:
/// folding `DepthRefused` back into `Capped`, which puts a "continue" affordance on the one run that
/// provably cannot continue — see `RunStatus`'s own doc and `LambdaCursor::raise_cap`'s refusal to clear
/// the depth latch.
///
/// `depth_capped` is what separates the two: the cursor latches `HitCap` for both producers, and only
/// the step cap can be raised out of.
fn lambda_run_status(c: &LambdaCursor) -> RunStatus {
    match c.status() {
        None => RunStatus::Running,
        Some(lambda::Status::Normalized) => RunStatus::Ended,
        Some(lambda::Status::HitCap) if c.depth_capped() => RunStatus::DepthRefused,
        Some(lambda::Status::HitCap) => RunStatus::Capped,
    }
}

/// Advance `leg` up to `budget` β-steps, then report where the run stands. `Session::run_lambda`'s
/// doc carries the argument for why this is chunked at all.
///
/// **A SPENT `budget` LEAVES THE RUN `Running`, AND THAT FALLS OUT OF THE LOOP RATHER THAN BEING
/// ASSERTED.** Nothing here writes a status: the answer comes from `lambda_run_status` reading the
/// cursor afterwards, and a cursor whose own cap is untouched reports `Running` however many chunks
/// have been spent against it. Folding the two together is the defect `RunStatus` was introduced to
/// prevent one layer in.
fn run_lambda_cursor(leg: &mut LambdaLeg, budget: u64) -> RunStatus {
    for _ in 0..budget {
        if !leg.step() {
            break;
        }
    }
    lambda_run_status(&leg.cursor)
}

/// The TM leg under `key`, with the entry it is in, or why there is none: `NoTmLeg` for a key no leg is under,
/// `TmAbsent` for one whose machine was refused.
///
/// OVER THE LEGS RATHER THAN THE `Session`, as the three beside it are, so that a caller can hold the session's default
/// key, its type or its language as it reads or steps a leg.
fn tm_leg<'a>(legs: &'a BTreeMap<String, TmEntry>, key: &str) -> Result<(&'a TmEntry, &'a TmLeg), SessionError> {
    let entry = legs.get(key).ok_or_else(|| SessionError::NoTmLeg(key.to_string()))?;
    Ok((entry, entry.tm.as_ref().map_err(|_| SessionError::TmAbsent)?))
}

/// `tm_leg`, to step, raise or rewind.
fn tm_leg_mut<'a>(legs: &'a mut BTreeMap<String, TmEntry>, key: &str) -> Result<&'a mut TmLeg, SessionError> {
    let entry = legs.get_mut(key).ok_or_else(|| SessionError::NoTmLeg(key.to_string()))?;
    entry.tm.as_mut().map_err(|_| SessionError::TmAbsent)
}

/// `tm_leg` for the rxm legs: `NoRxmLeg` for a key no leg is under, `RxmAbsent` for a program that did not lower.
fn rxm_leg<'a>(legs: &'a BTreeMap<String, RxmEntry>, key: &str) -> Result<(&'a RxmEntry, &'a RxmLeg), SessionError> {
    let entry = legs.get(key).ok_or_else(|| SessionError::NoRxmLeg(key.to_string()))?;
    Ok((entry, entry.leg.as_ref().map_err(|_| SessionError::RxmAbsent)?))
}

/// `rxm_leg`, to step, raise or rewind.
fn rxm_leg_mut<'a>(legs: &'a mut BTreeMap<String, RxmEntry>, key: &str) -> Result<&'a mut RxmLeg, SessionError> {
    let entry = legs.get_mut(key).ok_or_else(|| SessionError::NoRxmLeg(key.to_string()))?;
    entry.leg.as_mut().map_err(|_| SessionError::RxmAbsent)
}

impl TmEntry {
    fn status(&self) -> TmStatus {
        match &self.tm {
            Ok(leg) => TmStatus {
                available: true,
                reason: String::new(),
                width: leg.program().width,
                run: Some(leg.status()),
                // When the leg's own run stopped at a cap, a raised one can carry the cursor past it, to the halt
                // `value` reads or to a later cap, and the run has then gone as far as the cursor: its count is the
                // length beside that answer, or the "stopped after" count beside `Unfinished`.
                total_steps: if leg.compile_capped() {
                    self.total_steps.map(|compiled| compiled.max(leg.steps_taken()))
                } else {
                    self.total_steps
                },
            },
            Err(d) => {
                let reason = match d {
                    TmDecline::TooLarge => "the machine this program needs is too large to build".to_string(),
                    TmDecline::Overflow => {
                        format!("{} does not fit the encoding at any width up to the ceiling", tm::OVERFLOWING_NUMBER)
                    }
                    TmDecline::Lower(reason) => reason.clone(),
                };
                // `total_steps` is `None` here even when the field is `Some` — an `Overflow` decline
                // arrives with a real δ-count for the attempt that overflowed, and there is no cursor
                // for a caller to relate it to.
                TmStatus { available: false, reason, width: None, run: None, total_steps: None }
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many times this thread has run `compile_core_with_caps`, the one front end a session has: a test
    /// that builds legs and reads no change here has built them all over one `Core`.
    static FRONT_ENDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Session {
    /// Parse, typecheck, lint, desugar via `Prepared::from_program`, build the base `SourceMap`, and
    /// lower λ once, leaving both keyed leg tables empty so legs are built only when requested.
    pub fn compile_core_with_caps(
        language: Language,
        options: Options,
        src: &str,
        caps: tm::TmCaps,
        rxm_caps: tm::rxm::Caps,
    ) -> Compiled {
        #[cfg(test)]
        FRONT_ENDS.with(|n| n.set(n.get() + 1));
        let (program, mut diagnostics) = language.parse_with(src, ParseFor::Run, options);
        let Some(program) = program else {
            return Compiled { diagnostics, session: None };
        };
        diagnostics.extend(typeck::typecheck(&program));
        if diagnostics.iter().any(|d| d.severity == Severity::Error) {
            return Compiled { diagnostics, session: None };
        }
        // MIRRORS `analyze`'s OWN GATE, so the two paths cannot disagree about which programs get
        // linted: a program with no error-severity diagnostic — parse succeeded and `typecheck` above
        // added none — runs lints exactly once, here, before any of the fallible steps below get a
        // chance to add more diagnostics of their own. A warning is not a blocker: `session` is still
        // built past this point, unlike the early return above.
        diagnostics.extend(lints::check(&program));
        // A program that typechecked cannot fail this, but the error is mapped into diagnostics rather
        // than unwrapped: `typecheck` and `result_type` run inference twice over the same AST, and a
        // divergence between them must surface as a diagnostic, not as an abort inside a wasm module.
        let ty = match typeck::result_type(&program) {
            Ok(ty) => ty,
            Err(ds) => {
                diagnostics.extend(ds);
                return Compiled { diagnostics, session: None };
            }
        };

        let prepared = Prepared::from_program(&program);
        let map = SourceMap::build_base(prepared.core(), prepared.spans());
        let (lambda, initial_lambda) = match lambda::lower(prepared.core()) {
            Ok(t) => (Ok(LambdaLeg::new(&t, lambda::MAX_REDUCTION_STEPS)), Some(t)),
            Err(e) => (Err(e), None),
        };

        Compiled {
            diagnostics,
            session: Some(Session {
                language,
                lowered_curried: program.curried,
                prepared,
                ty,
                lambda,
                initial_lambda,
                map,
                tm_caps: caps,
                rxm_caps,
                rxm_legs: BTreeMap::new(),
                tm_legs: BTreeMap::new(),
                default_rxm_key: None,
                default_tm_key: None,
            }),
        }
    }

    /// Parse, typecheck, and build whichever legs the backends accept, the TM at a fitted or a pinned `width`, which
    /// only a char machine has: `compile_machine` refuses one beside the symbolic machine.
    ///
    /// Delegates Core + λ setup to `compile_core_with_caps`, then ensures the default O0 rxm leg and
    /// default `(O0, kind, width)` TM leg so existing 0-arg accessors keep working unchanged.
    pub fn compile_at(
        language: Language,
        options: Options,
        src: &str,
        kind: impl Into<MachineKind>,
        width: Option<usize>,
    ) -> Compiled {
        Session::compile_with_caps(language, options, src, kind, width, tm::TM_DEFAULT_CAPS, tm::rxm::DEFAULT_CAPS)
    }

    /// `compile_at` under auto-fit, the case almost every test here is about.
    #[cfg(test)]
    pub fn compile(src: &str, kind: impl Into<MachineKind>) -> Compiled {
        Session::compile_at(Language::Redextape, Options::default(), src, kind, None)
    }

    /// The TM run's and the rxm run's caps with each step cap at `steps` and every other cap at its default.
    pub fn step_caps(steps: u64) -> (tm::TmCaps, tm::rxm::Caps) {
        (tm::TmCaps { steps, ..tm::TM_DEFAULT_CAPS }, tm::rxm::Caps { steps, ..tm::rxm::DEFAULT_CAPS })
    }

    /// `compile_at` with the TM run's and the rxm run's budgets as parameters rather than constants.
    ///
    /// EVERY PRODUCT CALLER PASSES `TM_DEFAULT_CAPS` AND `tm::rxm::DEFAULT_CAPS`; the one export that passes others,
    /// `compileWithCaps`, is for tests. They are parameters because `TM_DEFAULT_CAPS` is 5,000,000
    /// δ-steps, so `char_entry`'s `HitCap` arm is otherwise only reachable by simulating five million steps and
    /// then five million more through the cursor to reach the same wall. A test that cannot afford that is
    /// a test that never runs, and the arm it cannot reach is the one where `TmLeg::compile_capped` holds and
    /// every question about a continued run is decided. With a budget of ten the same arm is reached in
    /// milliseconds, by the same code, from the same source program.
    ///
    /// **THE RXM BUDGET IS THE SAME HOOK FOR THE SAME REASON, FOUR TIMES OVER.** Each of the rxm cursor's
    /// caps — steps, stack, heap and saved-frame memory — ends the run its own way, and at `DEFAULT_CAPS`
    /// reaching the stack cap takes 100,000 frames and the heap and memory caps millions of cells and words.
    /// A small budget reaches each in a few instructions of an ordinary program.
    pub fn compile_with_caps(
        language: Language,
        options: Options,
        src: &str,
        kind: impl Into<MachineKind>,
        width: Option<usize>,
        caps: tm::TmCaps,
        rxm_caps: tm::rxm::Caps,
    ) -> Compiled {
        let mut compiled = Session::compile_core_with_caps(language, options, src, caps, rxm_caps);
        if let Some(session) = &mut compiled.session {
            let opt = OptConfig::default();
            let field_width = width.map_or(FieldWidth::Auto, FieldWidth::Pinned);
            let rxm_key = session.ensure_rxm_with(opt);
            let tm_key = session.ensure_tm_with(opt, TmMachine::new(kind.into(), field_width, RegTapes::Auto));
            session.default_rxm_key = Some(rxm_key);
            session.default_tm_key = Some(tm_key);
        }
        compiled
    }

    /// Number of distinct `OptConfig` lowerings currently kept live by `rxm_legs` or `tm_legs` and
    /// still present in `Prepared`.
    #[cfg(test)]
    pub fn lowering_count(&self) -> usize {
        let mut opts = std::collections::BTreeSet::new();
        for entry in self.rxm_legs.values() {
            opts.insert(entry.opt);
        }
        for entry in self.tm_legs.values() {
            opts.insert(entry.opt);
        }
        opts.into_iter().filter(|&opt| self.prepared.lowered_for(opt).is_some()).count()
    }

    /// Evict `opt`'s lowering from `Prepared` once no remaining rxm or TM leg references it.
    fn maybe_drop_lowering(&mut self, opt: OptConfig) {
        let still_used = self.rxm_legs.values().any(|e| e.opt == opt) || self.tm_legs.values().any(|e| e.opt == opt);
        if !still_used {
            self.prepared.drop_lowering(opt);
        }
    }

    /// Ensure an rxm leg exists for `opt`, returning its canonical `rxm_key`.
    ///
    /// **THE RXM PROGRAM RUNS TO ITS END HERE**, and it is the lowering `opt`'s TM legs run, so the leg's
    /// `rxm_owner` indexes the instructions its cursor steps. See `RxmLeg::run` for what the run costs a
    /// program that never halts.
    fn ensure_rxm_with(&mut self, opt: OptConfig) -> String {
        let key = flags::rxm_key(opt);
        if self.rxm_legs.contains_key(&key) {
            return key;
        }
        let entry = match self.prepared.lower(opt) {
            Ok(lowered) => {
                let owner_nodes = rxm_owners(lowered);
                let owners = encode_rxm_owners(&owner_nodes);
                let rxm_map = SourceMap { rxm_owner: owner_nodes, ..SourceMap::default() };
                let leg = Ok(RxmLeg::run(SharedProgram(Rc::clone(lowered)), self.rxm_caps));
                RxmEntry { opt, leg, rxm_map, owners }
            }
            Err(e) => RxmEntry { opt, leg: Err(e.clone()), rxm_map: SourceMap::default(), owners: Vec::new() },
        };
        self.rxm_legs.insert(key.clone(), entry);
        key
    }

    /// Ensure a TM leg exists for `(opt, machine)`, returning its key.
    fn ensure_tm_with(&mut self, opt: OptConfig, machine: TmMachine) -> String {
        let key = machine.key(opt);
        if !self.tm_legs.contains_key(&key) {
            let entry = match machine {
                TmMachine::Char(kind, width) => self.char_entry(opt, kind, width),
                TmMachine::Symbolic(reg_tapes) => self.symbolic_entry(opt, reg_tapes),
            };
            self.tm_legs.insert(key.clone(), entry);
        }
        key
    }

    /// The entry of a leg of the symbolic machine, its run performed.
    fn symbolic_entry(&mut self, opt: OptConfig, reg_tapes: RegTapes) -> TmEntry {
        let declined =
            |why| TmEntry { opt, total_steps: None, tm: Err(why), tm_map: SourceMap::default(), owners: Vec::new() };
        let lowered = match self.prepared.lower(opt) {
            Ok(lowered) => lowered,
            Err(e) => return declined(TmDecline::Lower(tm_decline_reason(e))),
        };
        let lowering = match symbolic::lower_for(&lowered.program, opt, reg_tapes) {
            Ok(Some(lowering)) => lowering,
            Ok(None) => return declined(TmDecline::TooLarge),
            // A count out of range, which no flags line gives.
            Err(e) => return declined(TmDecline::Lower(e.to_string())),
        };
        let tm_map = source_map_from_tm(build_symbolic_tm_map(lowered, &lowering));
        let (leg, steps) = SymbolicLeg::run(lowering.machine, self.tm_caps, &tm_map);
        let leg = TmLeg::Symbolic(leg);
        let owners = encode_tm_owners(leg.program(), &tm_map.tm_name_to_node);
        TmEntry { opt, total_steps: Some(steps), tm: Ok(leg), tm_map, owners }
    }

    /// The entry of a leg of a unary or binary machine, its run performed.
    ///
    /// **THE MACHINE RUNS FIRST, AND THE MAP IS BUILT AT THE WIDTH IT RAN AT.** The map keys the TM half on
    /// state NAMES, and names depend on the field width, so a map built at `MIN_FIELD_WIDTH` before the run would leave
    /// `tm_owner` with no answer for many of the states a wider run bills to an instruction.
    /// `every_billed_state_resolves_at_the_width_the_run_fitted` below holds all of them. One `Prepared` holds
    /// the desugar and the lowering, so the run reads the lowering before the width is known and the map is
    /// built from the same `Prepared` after it.
    fn char_entry(&mut self, opt: OptConfig, kind: EncodingKind, width: FieldWidth) -> TmEntry {
        let pinned = match width {
            FieldWidth::Auto => None,
            FieldWidth::Pinned(w) => Some(w),
        };
        // A lowering that failed answers as `run_tm_described` does for the same `Core`, so the decline below
        // reads one `Err` whichever step refused.
        let described = match (self.prepared.lower(opt), pinned) {
            (Ok(l), None) => tm::run_tm_described_program_with(&l.program, opt, kind, self.ty.clone(), self.tm_caps),
            (Ok(l), Some(w)) => {
                tm::run_tm_described_program_at_with(&l.program, opt, kind, self.ty.clone(), self.tm_caps, w)
            }
            (Err(e), _) => Err(TmRun::LowerError(e.clone())),
        };
        // `described` ERRS ONLY FOR A PROGRAM THAT NEVER RAN. The lowering's `Err` is `LowerError`, and
        // the described run has TWO fallible calls: `sized` (the four pre-checked layout refusals,
        // `Err(TooLarge)`) and `attempt`'s `Option` (the fifth — the state ceiling, only knowable once that
        // width's gadgets are built — folded into `Err(TooLarge)` the same way); the pinned twin adds a width out
        // of range, also `TooLarge`. `Overflow` is NOT an `Err` — overflowing at the last width tried returns `Ok`
        // with a machine attached — so the decline for it is read off `d.run`: two matches, not one.

        // Read off the `Ok` BEFORE the match consumes it, so every run that STARTED reports its own
        // count — including an `Overflow` arriving inside an `Ok`, which may decline the leg
        // and still ran. See the field's doc for where a declined leg's length is withheld.
        let total_steps = described.as_ref().ok().map(|d| d.steps);
        let kept = match described {
            Err(TmRun::TooLarge) => Err(TmDecline::TooLarge),
            Err(TmRun::LowerError(e)) => Err(TmDecline::Lower(tm_decline_reason(&e))),
            // `described`'s `Err` is only ever `LowerError` or `TooLarge` — both matched above — so this
            // arm is unreachable today, for the reasons the comment on its `Err` gives. It is a mapping rather than an
            // `unreachable!()` because that macro is a panic, and a panic under wasm aborts the module; a future `Err`
            // variant becomes a legible decline instead.
            Err(other) => Err(TmDecline::Lower(format!("the program could not be lowered: {other:?}"))),
            Ok(d) => match d.run {
                // A pinned width's overflow is the run that was asked for, so it is kept, to be stepped to its
                // halt in the guard. Under auto-fit it means no width up to the ceiling fits, which is a decline.
                TmRun::Overflow if pinned.is_some() => Ok((d.header, d.machine, RunEnd::Overflowed)),
                TmRun::Overflow => Err(TmDecline::Overflow),
                TmRun::TooLarge => Err(TmDecline::TooLarge),
                TmRun::LowerError(e) => Err(TmDecline::Lower(tm_decline_reason(&e))),
                // `Ran` and `HitCap` BOTH yield a working cursor, and that is the point of the split:
                // a run that spent its budget is resumable through `raise_tm_cap`, so flattening it
                // into a decline would throw away a leg the user can still drive.
                TmRun::Ran { tapes } => Ok((d.header, d.machine, RunEnd::Halted(tapes))),
                TmRun::HitCap => Ok((d.header, d.machine, RunEnd::NoHalt)),
            },
        };
        let (tm, tm_map, owners) = match kept {
            Ok((header, machine, end)) => {
                // AT THE WIDTH THE MACHINE RAN AT, for the reason this function's doc gives.
                let enc = kind.at(header.width);
                let raw_map = match self.prepared.lowered_for(opt).and_then(Result::ok) {
                    Some(lowered) => build_tm_map(lowered, &*enc, opt.frame_mode()),
                    None => TmMap::default(),
                };
                let tm_map = source_map_from_tm(raw_map);
                let width_from = if pinned.is_some() { FieldFrom::Pinned } else { FieldFrom::Fit };
                let leg = TmLeg::Char(CharLeg::new(kind, width_from, &header, machine, self.tm_caps, end, &tm_map));
                let owners = encode_tm_owners(leg.program(), &tm_map.tm_name_to_node);
                (Ok(leg), tm_map, owners)
            }
            Err(decline) => (Err(decline), SourceMap::default(), Vec::new()),
        };
        TmEntry { opt, total_steps, tm, tm_map, owners }
    }

    /// Parse `flags_line` for `view` (`Rxm`, `Clif`, `Llvm`, or `Asm`), ensure its rxm lowering and
    /// leg exist, and return the canonical `rxm_key`. A key that already has a leg keeps it, its cursor
    /// where it stands: `rewind_rxm_for` puts it back at step 0.
    ///
    /// # Errors
    ///
    /// `NotOverRxm` for `View::Tm`, or `Flags` with the error `parse_leg_line` returns.
    pub fn ensure_rxm_for(&mut self, view: View, flags_line: &str) -> Result<String, EnsureError> {
        if view == View::Tm {
            return Err(EnsureError::NotOverRxm { view: view.name().to_owned() });
        }
        let parsed = parse_leg_line(view, flags_line)?;
        Ok(self.ensure_rxm_with(parsed.opt))
    }

    /// Parse `flags_line` for `View::Tm`, ensure its lowering and TM leg exist, and return its canonical
    /// `tm_key`. A key that already has a leg keeps it, its cursor where it stands: `rewind_tm_for` puts
    /// it back at step 0.
    ///
    /// # Errors
    ///
    /// `Flags` with the error `parse_leg_line` returns.
    pub fn ensure_tm(&mut self, flags_line: &str) -> Result<String, EnsureError> {
        let parsed = parse_leg_line(View::Tm, flags_line)?;
        let machine = TmMachine::new(
            parsed.encoding.unwrap_or(flags::VIEW_ENCODING),
            parsed.field_width.unwrap_or(FieldWidth::Auto),
            parsed.reg_tapes.unwrap_or_default(),
        );
        Ok(self.ensure_tm_with(parsed.opt, machine))
    }

    /// Remove the rxm leg for `key` and drop its `Prepared` lowering if no other leg references it.
    pub fn drop_rxm(&mut self, key: &str) {
        if let Some(entry) = self.rxm_legs.remove(key) {
            self.maybe_drop_lowering(entry.opt);
        }
    }

    /// Remove the TM leg for `key` and drop its `Prepared` lowering if no other leg references it.
    pub fn drop_tm(&mut self, key: &str) {
        if let Some(entry) = self.tm_legs.remove(key) {
            self.maybe_drop_lowering(entry.opt);
        }
    }

    /// The encoded `i32` owner table for `key`'s rxm instructions, or empty if absent or declined.
    pub fn rxm_owner_for(&self, key: &str) -> &[i32] {
        self.rxm_legs.get(key).map_or(&[], |e| &e.owners)
    }

    /// The encoded `i32` owner table for `key`'s TM states, or empty if absent or declined.
    pub fn tm_owner_for(&self, key: &str) -> &[i32] {
        self.tm_legs.get(key).map_or(&[], |e| &e.owners)
    }

    // --- the λ leg ----------------------------------------------------------------------------

    pub fn lambda_status(&self) -> LambdaStatus {
        match &self.lambda {
            Ok(leg) => LambdaStatus {
                available: true,
                reason: String::new(),
                node: None,
                run: Some(lambda_run_status(&leg.cursor)),
            },
            Err(e) => {
                let (LowerError::StatefulClosure { node }
                | LowerError::Unsupported { node, .. }
                | LowerError::TooDeep { node }) = e;
                LambdaStatus { available: false, reason: e.to_string(), node: Some(*node), run: None }
            }
        }
    }

    /// Advance one β-step. `false` once the run has ended — normalized, capped, or depth-refused — and
    /// it keeps answering `false` rather than restarting.
    ///
    /// **`false` DOES NOT SAY WHICH; `lambda_status().run` DOES.** Deciding whether to offer a
    /// "continue" affordance means telling `Capped` from the other two, and this return value cannot.
    pub fn step_lambda(&mut self) -> Result<bool, SessionError> {
        let leg = self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(leg.step())
    }

    /// Advance up to `budget` β-steps, then report how the run stands.
    ///
    /// **CHUNKED RATHER THAN RUN-TO-CAP, AND THAT IS A UI REQUIREMENT.** `MAX_REDUCTION_STEPS` is
    /// 5,000,000; a single call that spends all of it blocks the browser's main thread with no
    /// progress and no way to cancel. A caller loops on `Running` and yields between chunks, which
    /// costs ~100 crossings at a 50,000-step chunk instead of five million.
    ///
    /// **A SPENT `budget` IS NOT A SPENT CAP.** Exhausting `budget` leaves the run `Running`; only
    /// the cursor's own cap yields `Capped`. This is the same distinction `RunStatus` was introduced
    /// for one layer in — folding them together would offer "continue" on a run that has merely
    /// paused, and hide it from the one run that can actually take it.
    ///
    /// Returns `RunStatus` rather than `bool` for the reason `step_lambda`'s doc records: `false`
    /// answers every end condition identically, and a renderer cannot act on that. **IT DOES NOT
    /// RE-READ `lambda_status()` FOR ITS ANSWER.** `run_lambda_cursor` answers a bare `RunStatus` off
    /// the cursor it was handed, so there is no `Option` to unwrap and no unreachable arm to justify.
    pub fn run_lambda(&mut self, budget: u64) -> Result<RunStatus, SessionError> {
        let leg = self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(run_lambda_cursor(leg, budget))
    }

    /// `LambdaState::render(cursor, byte_budget, depth_cap)` and nothing else: the
    /// `redex`/`redex_span`/`owner` fields of the returned `LambdaState` are all read off the cursor inside
    /// `render`, so nothing has to come back in here.
    pub fn lambda_state(&self, byte_budget: usize) -> Result<LambdaState, SessionError> {
        let leg = self.lambda.as_ref().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(LambdaState::render(&leg.cursor, byte_budget, MAX_PRINT_DEPTH))
    }

    /// The term at `step` as a `LambdaTree`, or the term's size when it exceeds `node_budget`.
    /// At step 0 it carries `node_to_lambda`'s links, so every construct the map places is
    /// reachable; at a later step, the owner tags.
    pub fn lambda_tree(&self, step: u64, node_budget: usize) -> Result<TreeAt, SessionError> {
        let leg = self.lambda.as_ref().map_err(|_| SessionError::LambdaAbsent)?;
        Ok(leg.tree(step, node_budget, &self.map.node_to_lambda))
    }

    /// Extend a capped run's budget. Additive and saturating; clears `HitCap` only when the STEP CAP
    /// produced it, never the depth guard — extending a budget cannot make a term shallower.
    pub fn raise_lambda_cap(&mut self, extra: u64) -> Result<(), SessionError> {
        let leg = self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?;
        leg.cursor.raise_cap(extra);
        Ok(())
    }

    /// Back to step 0 under compile's cap.
    pub fn rewind_lambda(&mut self) -> Result<(), SessionError> {
        self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?.rewind();
        Ok(())
    }

    /// Drop the λ checkpoints no tree from `step` on needs, as `LambdaCheckpoints::forget_before` does; a
    /// tree asked for before them is answered at the oldest kept after step 0.
    pub fn forget_lambda_before(&mut self, step: u64) -> Result<(), SessionError> {
        self.lambda.as_mut().map_err(|_| SessionError::LambdaAbsent)?.forget_before(step);
        Ok(())
    }

    /// The λ leg's answer, decoded against the program's type.
    ///
    /// `Unfinished` UNTIL THE RUN ENDS, and that is a check on `RunStatus` rather than on the shape
    /// of the term. A term mid-reduction can happen to *look* like a Church numeral — a partially
    /// reduced `40 + 2` passes through terms that decode — so decoding whatever the cursor currently
    /// holds would report an answer that is not the program's.
    ///
    /// A FUNCTION READS AS AN OPAQUE VALUE, as on every leg, not as its normal form, which the λ view already shows.
    /// `Undecodable`, a value nested too deep or one whose named types nest too deep or cost too much to expand, is a
    /// fact the UI says rather than show an empty field.
    ///
    /// `TooLargeToPrint` IS A THIRD OUTCOME, DISTINCT FROM BOTH: `decode_lambda_ty_opaque` answered
    /// `Some(v)` — the decode succeeded — and only `decoded_value`'s capped print refused. See `Decoded`'s own doc.
    pub fn lambda_value(&self) -> Result<Decoded, SessionError> {
        let leg = self.lambda.as_ref().map_err(|_| SessionError::LambdaAbsent)?;
        if self.lambda_status().run != Some(RunStatus::Ended) {
            return Ok(Decoded::Unfinished);
        }
        Ok(decoded_or_undecodable(
            lambda::decode_lambda_ty_opaque(leg.cursor.term(), &self.ty),
            &self.ty,
            self.language,
        ))
    }

    /// Rebuild the λ cursor with a small cap, so a test has something to raise from. TEST-ONLY: there
    /// is no product reason to lower a budget, and `LambdaCursor` has no API for it — this restarts
    /// the run from the term the cursor currently holds, which is fine for a fresh session and would
    /// silently discard progress on any other.
    #[cfg(test)]
    fn cap_lambda_at(&mut self, cap: u64) {
        if let Ok(leg) = &mut self.lambda {
            let fresh = LambdaLeg::new(leg.cursor.term(), cap);
            *leg = fresh;
        }
    }

    // --- the TM leg ---------------------------------------------------------------------------

    /// `tm_status` for `key`'s leg.
    pub fn tm_status_for(&self, key: &str) -> TmStatus {
        match self.tm_legs.get(key) {
            Some(entry) => entry.status(),
            None => TmStatus {
                available: false,
                reason: SessionError::NoTmLeg(key.to_string()).to_string(),
                width: None,
                run: None,
                total_steps: None,
            },
        }
    }

    /// `tm_compile_capped` for `key`'s leg.
    pub fn tm_compile_capped_for(&self, key: &str) -> Result<bool, SessionError> {
        let (_, leg) = tm_leg(&self.tm_legs, key)?;
        Ok(leg.compile_capped())
    }

    /// `tm_program` for `key`'s leg.
    pub fn tm_program_for(&self, key: &str) -> Result<TmProgram, SessionError> {
        let (_, leg) = tm_leg(&self.tm_legs, key)?;
        Ok(leg.program().clone())
    }

    /// `step_tm` for `key`'s leg.
    pub fn step_tm_for(&mut self, key: &str) -> Result<bool, SessionError> {
        Ok(tm_leg_mut(&mut self.tm_legs, key)?.step())
    }

    /// `tm_state` for `key`'s leg.
    pub fn tm_state_for(&self, key: &str, radius: usize) -> Result<TmState, SessionError> {
        let (entry, leg) = tm_leg(&self.tm_legs, key)?;
        Ok(leg.state(&entry.tm_map, radius, &self.ty, self.language))
    }

    /// `tape_slice` for `key`'s leg.
    pub fn tape_slice_for(&self, key: &str, tape: usize, from: usize, to: usize) -> Result<Vec<String>, SessionError> {
        let (_, leg) = tm_leg(&self.tm_legs, key)?;
        leg.tape_slice(tape, from, to)
    }

    /// `raise_tm_cap` for `key`'s leg.
    pub fn raise_tm_cap_for(&mut self, key: &str, extra_steps: u64, extra_cells: u64) -> Result<(), SessionError> {
        tm_leg_mut(&mut self.tm_legs, key)?.raise_cap(extra_steps, extra_cells);
        Ok(())
    }

    /// `rewind_tm` for `key`'s leg.
    pub fn rewind_tm_for(&mut self, key: &str) -> Result<(), SessionError> {
        tm_leg_mut(&mut self.tm_legs, key)?.rewind();
        Ok(())
    }

    /// `tm_value` for `key`'s leg.
    pub fn tm_value_for(&self, key: &str) -> Result<Decoded, SessionError> {
        let (_, leg) = tm_leg(&self.tm_legs, key)?;
        Ok(leg.value(&self.ty, self.language))
    }

    pub fn tm_status(&self) -> TmStatus {
        match self.default_tm_key.as_deref() {
            Some(key) => self.tm_status_for(key),
            None => TmStatus {
                available: false,
                reason: "no default TM leg".to_string(),
                width: None,
                run: None,
                total_steps: None,
            },
        }
    }

    /// Whether `compile`'s run of the TM leg stopped at a step or cells cap, `total_steps` where it stopped, rather
    /// than at a final configuration. The step line writes that total `of T+`, since it is not the run's length;
    /// `tm_status().run` cannot say so, as it reads the cursor, which starts at step 0.
    pub fn tm_compile_capped(&self) -> Result<bool, SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        self.tm_compile_capped_for(key)
    }

    /// The cached projection, cloned — never a re-walk. The `map` demo is 3,203 states over 344,999
    /// steps, and re-projecting per step is the cost the `TmProgram`/`TmState` split exists to avoid.
    ///
    /// AVAILABILITY IS READ OFF `tm`, the same place `tm_status` reads it, so the two cannot disagree
    /// about whether this leg is there.
    pub fn tm_program(&self) -> Result<TmProgram, SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        self.tm_program_for(key)
    }

    /// Advance one δ-step. `false` once the run has halted or hit a cap — `tm_status().run` says
    /// which, and is the only thing that can.
    pub fn step_tm(&mut self) -> Result<bool, SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        Ok(tm_leg_mut(&mut self.tm_legs, key)?.step())
    }

    /// The cursor's machine with `radius` cells of tape round each head, and once it stands in an accept state,
    /// the HEAP cells the result reaches (`TmState::result`), where the cursor's tapes decode by `self.ty` to a value
    /// that prints, as `tm_value` decodes and prints the answer once the cursor reports the halt, and `self.ty` holds
    /// no function: the one result a view lights cells for, as `ResultCells` and `cells_light` say.
    pub fn tm_state(&self, radius: usize) -> Result<TmState, SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        self.tm_state_for(key, radius)
    }

    /// Cells `from..to` of tape `tape`, each as its text, in the same materialized coordinates `tm_state` reports its
    /// `heads` and `window_start` in — so a scrolling renderer can relate the two.
    ///
    /// AN ABSENT TAPE ANSWERS `Err` rather than indexing out of bounds. `from`/`to` need no such guard, because the leg
    /// clamps both to the tape.
    pub fn tape_slice(&self, tape: usize, from: usize, to: usize) -> Result<Vec<String>, SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        self.tape_slice_for(key, tape, from, to)
    }

    /// Extend a capped run's budget. Additive and saturating, like the λ leg's.
    pub fn raise_tm_cap(&mut self, extra_steps: u64, extra_cells: u64) -> Result<(), SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        tm_leg_mut(&mut self.tm_legs, key)?.raise_cap(extra_steps, extra_cells);
        Ok(())
    }

    /// Back to step 0 under compile's caps.
    pub fn rewind_tm(&mut self) -> Result<(), SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        tm_leg_mut(&mut self.tm_legs, key)?.rewind();
        Ok(())
    }

    /// The TM leg's answer, decoded from the run `compile` already performed.
    ///
    /// **NO SECOND RUN.** `ensure_tm_with` simulates the machine to a halt, and driving the cursor for the same answer
    /// would simulate the run twice. The cursor exists for WATCHING a run.
    ///
    /// **THE CURSOR IS THE FALLBACK, AND ONLY THE FALLBACK.** A `HitCap` compile records no halt, and
    /// `raise_tm_cap` then lets a caller drive the cursor to one; read alone, that record would answer `Unfinished`
    /// forever beside a `tm_status().run` of `Ended`. The fallback decodes tapes the cursor already holds, so there
    /// is still no second run, and `Unfinished` means no final configuration at all.
    ///
    /// **A CURSOR HALTED IN THE OVERFLOW GUARD ANSWERS A `Fault`, NEVER A VALUE**: a capped attempt can stop before
    /// the number that outgrows its width is written, and the guard's tapes hold fields cut to that width. The fault
    /// names the width, or the symbolic machine's 64-bit range; `tm_status().run` reads `Ended`, since it did halt.
    ///
    /// `TooLargeToPrint` is a real outcome too: the decode succeeded and only `decoded_value`'s capped print refused.
    pub fn tm_value(&self) -> Result<Decoded, SessionError> {
        let key = self.default_tm_key.as_deref().ok_or(SessionError::TmAbsent)?;
        self.tm_value_for(key)
    }

    // --- the rxm leg --------------------------------------------------------------------------

    /// `rxm_status` for `key`'s leg.
    pub fn rxm_status_for(&self, key: &str) -> RxmStatus {
        match self.rxm_legs.get(key) {
            Some(entry) => match &entry.leg {
                Ok(leg) => leg.status(),
                Err(e) => RxmStatus {
                    available: false,
                    reason: rxm_decline_reason(e),
                    run: None,
                    cap: None,
                    total_steps: None,
                },
            },
            None => RxmStatus {
                available: false,
                reason: SessionError::NoRxmLeg(key.to_string()).to_string(),
                run: None,
                cap: None,
                total_steps: None,
            },
        }
    }

    /// `rxm_compile_capped` for `key`'s leg.
    pub fn rxm_compile_capped_for(&self, key: &str) -> Result<bool, SessionError> {
        let (_, leg) = rxm_leg(&self.rxm_legs, key)?;
        Ok(matches!(leg.end, RxmEnd::Capped(trace::RxmCap::Steps)))
    }

    /// `rxm_program` for `key`'s leg.
    pub fn rxm_program_for(&self, key: &str) -> Result<RxmProgram, SessionError> {
        let (_, leg) = rxm_leg(&self.rxm_legs, key)?;
        Ok(leg.program.clone())
    }

    /// `step_rxm` for `key`'s leg.
    pub fn step_rxm_for(&mut self, key: &str) -> Result<bool, SessionError> {
        Ok(rxm_leg_mut(&mut self.rxm_legs, key)?.step())
    }

    /// `rxm_state` for `key`'s leg.
    pub fn rxm_state_for(&self, key: &str, window: RxmWindow) -> Result<RxmState, SessionError> {
        let (entry, leg) = rxm_leg(&self.rxm_legs, key)?;
        Ok(leg.state(&entry.rxm_map, window, &self.ty, self.language))
    }

    /// `raise_rxm_cap` for `key`'s leg.
    pub fn raise_rxm_cap_for(&mut self, key: &str, extra_steps: u64) -> Result<(), SessionError> {
        rxm_leg_mut(&mut self.rxm_legs, key)?.cursor.raise_cap(extra_steps);
        Ok(())
    }

    /// `rewind_rxm` for `key`'s leg.
    pub fn rewind_rxm_for(&mut self, key: &str) -> Result<(), SessionError> {
        rxm_leg_mut(&mut self.rxm_legs, key)?.rewind();
        Ok(())
    }

    /// `rxm_value` for `key`'s leg.
    pub fn rxm_value_for(&self, key: &str) -> Result<Decoded, SessionError> {
        let (_, leg) = rxm_leg(&self.rxm_legs, key)?;
        Ok(leg.value(&self.ty, self.language))
    }

    /// `clif_input` for `key`'s leg.
    pub fn clif_input_for(&self, key: &str) -> Option<ClifInputRef<'_>> {
        let (_, leg) = rxm_leg(&self.rxm_legs, key).ok()?;
        Some(ClifInputRef { program: leg.source.program(), ty: &self.ty, caps: leg.caps, language: self.language })
    }

    /// Whether the rxm leg is there, how its cursor stands and which cap stopped it — see `RxmStatus`. `run`
    /// and `cap` are read off the CURSOR, and `total_steps` off `compile`'s run until a raised cap carries the cursor
    /// past it, the split `tm_status` makes.
    pub fn rxm_status(&self) -> RxmStatus {
        match self.default_rxm_key.as_deref() {
            Some(key) => self.rxm_status_for(key),
            None => RxmStatus {
                available: false,
                reason: "no default rxm leg".to_string(),
                run: None,
                cap: None,
                total_steps: None,
            },
        }
    }

    /// Whether `compile`'s run of the rxm leg stopped at its step cap, so that `total_steps` is the cap rather than
    /// the run's length, and the step line writes it `of T+`: a raised cap carries the run further. A stack, heap
    /// or memory cap answers `false`, since no raise resumes that run and its `total_steps` is where it ends.
    pub fn rxm_compile_capped(&self) -> Result<bool, SessionError> {
        let key = self.default_rxm_key.as_deref().ok_or(SessionError::RxmAbsent)?;
        self.rxm_compile_capped_for(key)
    }

    /// The cached listing, cloned — never printed again. Built once per leg, as `tm_program`'s
    /// projection is, and read off the leg's own `Result`, the same place `rxm_status` reads availability.
    pub fn rxm_program(&self) -> Result<RxmProgram, SessionError> {
        let key = self.default_rxm_key.as_deref().ok_or(SessionError::RxmAbsent)?;
        self.rxm_program_for(key)
    }

    /// Advance one instruction, or count the fault the cursor met as the step that ends the run (`RxmLeg::step`).
    /// `false` once the run has halted, faulted or been capped — `rxm_status().run` and `.cap` say which, and are the
    /// only thing that can.
    pub fn step_rxm(&mut self) -> Result<bool, SessionError> {
        let key = self.default_rxm_key.as_deref().ok_or(SessionError::RxmAbsent)?;
        Ok(rxm_leg_mut(&mut self.rxm_legs, key)?.step())
    }

    /// The cursor's machine cut to `window` — `RxmState::window` with the leg's own map, so `source_node` resolves
    /// (`ensure_rxm_with`'s doc says why that map indexes this cursor's program), and the result's cells only where the
    /// program's type decodes the result to a value `rxm_value` prints. Its `step` is the leg's count, `RxmLeg::steps`,
    /// one past the cursor's at a fault.
    pub fn rxm_state(&self, window: RxmWindow) -> Result<RxmState, SessionError> {
        let key = self.default_rxm_key.as_deref().ok_or(SessionError::RxmAbsent)?;
        self.rxm_state_for(key, window)
    }

    /// Extend the step budget, additively and saturating. It resumes a run the STEP cap stopped and nothing
    /// else — `RxmCursor::raise_cap`'s rule — so raising it on a run a stack, heap or memory cap stopped, or
    /// on one that ended, is harmless and changes nothing a caller can see.
    pub fn raise_rxm_cap(&mut self, extra_steps: u64) -> Result<(), SessionError> {
        let key = self.default_rxm_key.as_deref().ok_or(SessionError::RxmAbsent)?;
        rxm_leg_mut(&mut self.rxm_legs, key)?.cursor.raise_cap(extra_steps);
        Ok(())
    }

    /// Back to step 0 under compile's caps.
    pub fn rewind_rxm(&mut self) -> Result<(), SessionError> {
        let key = self.default_rxm_key.as_deref().ok_or(SessionError::RxmAbsent)?;
        rxm_leg_mut(&mut self.rxm_legs, key)?.rewind();
        Ok(())
    }

    /// The rxm leg's answer: `rr` decoded by the program's type (`tm::decode_rxm_ty_opaque`), from the run `compile`
    /// performed.
    ///
    /// **AVAILABLE AT STEP 0, NOT ONLY AT THE END, BECAUSE THE ANSWER IS NOT THE CURSOR'S.** `compile` ran the
    /// program to its end, so a halted or faulted run has its answer before the cursor takes a step — as
    /// `tm_value` has, and unlike `lambda_value`, whose compile never reduces. Waiting for the cursor would
    /// withhold a known answer and invite a caller to step five million instructions to get it.
    ///
    /// **THE CURSOR IS THE FALLBACK, AND ONLY THE FALLBACK**, for `tm_value`'s reason: a compile the step cap
    /// stopped has no answer, and `raise_rxm_cap` can then carry the cursor to a halt or a fault that
    /// `compile`'s run never reached. The fallback decodes what the cursor already holds — no second run —
    /// but it COPIES THE HEAP: `decode_rxm_ty_opaque` reads an `RxmOutcome`, which owns its heap, and the cursor
    /// cannot give its heap away without being consumed (`RxmCursor::into_outcome`). The copy is paid per
    /// call, only on this path, and only for a run that outlasted its compile.
    ///
    /// `Unfinished` therefore means there is no end ANYWHERE: `compile`'s run was capped and the cursor has not
    /// since ended. For a run a stack, heap or memory cap stopped that is permanent, since no raise resumes it,
    /// and `rxm_status().cap` is how a renderer tells that apart from a step cap it can raise.
    ///
    /// `Fault` is a run that ended in a fault, in `rxm_fault`'s wording; `Undecodable` a halt whose value is
    /// past one of the decoder's limits (a function decodes, as an opaque value); `TooLargeToPrint` a decode that
    /// succeeded and a value `decoded_value`'s capped print refused. See `Decoded`'s table.
    pub fn rxm_value(&self) -> Result<Decoded, SessionError> {
        let key = self.default_rxm_key.as_deref().ok_or(SessionError::RxmAbsent)?;
        self.rxm_value_for(key)
    }

    /// The rxm leg's program, the program's type and language and the caps `compile` ran it under, for the CLIF, LLVM
    /// and machine code packages; `None` when the rxm leg is absent, since then there is no `Program` to send.
    ///
    /// **COMPILE'S CAPS, NOT THE CURSOR'S**, which a raised cap may have moved: a leg built from this starts at step 0,
    /// where `rewind_rxm` puts the rxm cursor back under compile's caps.
    pub fn clif_input(&self) -> Option<ClifInputRef<'_>> {
        self.clif_input_for(self.default_rxm_key.as_deref()?)
    }

    // --- the reference leg --------------------------------------------------------------------

    /// The reference interpreter's answer — the ground truth `three_way_oracle.rs` checks both
    /// backends against, surfaced so a disagreement is visible in the product rather than only in CI.
    ///
    /// A METHOD RATHER THAN A FREE `evaluate(src)`, so the front end runs once. See the `prepared` field.
    ///
    /// `RunError::Static` IS STRUCTURALLY UNREACHABLE HERE: `compile` answers `session: None` for any
    /// program with an error-severity diagnostic, so a `Session` existing at all means the static
    /// half already passed. Only `RuntimeError` can arrive.
    ///
    /// **THIS BLOCKS ITS CALLER FOR ITS WHOLE WORST CASE, AND CANNOT BE CHUNKED.** `interp::eval` runs
    /// at `DEFAULT_BUDGET` — 5,000,000 steps — inside one uninterruptible call. That is precisely the
    /// cost `run_lambda`'s chunking exists to avoid, and its justification applies here word for word:
    /// a five-million-step run in one call blocks the main thread with no progress and no cancellation.
    /// It is not hypothetical: the TM-decline fixture, `let mut n = 1; while n > 0 { n = n + 1; } n`,
    /// spends the entire budget inside one boundary call before answering `Fault`.
    ///
    /// **`eval` IS NOT RESUMABLE, so there is no chunked version to write.** It is a recursive
    /// tree-walker with no cursor, no saved continuation and no way to be stopped halfway and
    /// re-entered — unlike `LambdaCursor`, which is why `run_lambda` could be chunked and this cannot.
    /// A future reader should not go looking for the trick; the affordance is `evaluate_with_budget`,
    /// which lets a caller choose how long a freeze it is willing to take.
    ///
    /// **NEITHER METHOD IS CACHED, and that is a known cost rather than an oversight.** Every call
    /// re-runs the interpreter from the top, so a renderer that calls this twice pays twice. It is left
    /// that way deliberately: a cache would have to be keyed by budget, since a `Fault` produced by
    /// exhausting a small budget is not an answer about the program and must not be served to a caller
    /// who asked for a larger one.
    ///
    /// **CAN ANSWER `Decoded::TooLargeToPrint`, AS THE DECODED LEGS CAN**, and here for a limit on depth or types
    /// too, which a decode meets first. As for size, `Builtin::Tail` is an O(1) `Rc` clone, the sharing
    /// `Instr::Tail` uses on the rxm heap, so an ordinary non-recursive `tails`-style program builds an
    /// `m`-suffix shared `Value` in O(m) interpreter steps, and `decoded_value` refuses to print it past
    /// `MAX_PRINT_NODES` rather than walking it uncapped.
    pub fn evaluate(&self) -> Decoded {
        decoded_of(redextape_core::interp::eval(self.prepared.core()), &self.ty, self.language)
    }

    /// The reference interpreter's answer under a budget the CALLER chooses, instead of
    /// `interp::DEFAULT_BUDGET`.
    ///
    /// **IT BOUNDS THE FREEZE, NOT THE ANSWER.** `evaluate` cannot be chunked — see its doc — so the
    /// only thing a caller can control is how many steps it is willing to stop for. Everything else is
    /// identical: same interpreter, same `Decoded`, and on any program that finishes inside the budget,
    /// the same value `evaluate` gives.
    ///
    /// A BUDGET TOO SMALL IS NOT AN ERROR CONDITION. It arrives as `Fault { message }`, the same shape a
    /// genuine runtime fault takes, with the message naming the budget it exceeded — so a caller
    /// wanting to tell "it needs longer" from "it is wrong" reads the message. Flattening them would
    /// have needed a `Decoded` state of its own for something the interpreter itself does not
    /// distinguish.
    ///
    /// NOT CACHED, exactly like `evaluate`, and for the reason recorded there.
    pub fn evaluate_with_budget(&self, budget: u64) -> Decoded {
        decoded_of(redextape_core::interp::eval_with_budget(self.prepared.core(), budget), &self.ty, self.language)
    }

    /// The source text a Core node came from. NOT a leg method — the map exists whenever a session
    /// does, so this needs no `Result`. `None` where the lowering recorded nothing, with deliberately
    /// no fallback to a nearby node.
    pub fn source_span(&self, node: NodeId) -> Option<Span> {
        self.map.source_span(node)
    }

    /// The Core source nodes and initial λ text, spans, and nodes with empty `tm_owner` and `rxm_owner`: what the web
    /// app reads, each leg's owner column coming with the leg (`tm_owner_for`, `rxm_owner_for`).
    ///
    /// BUILT ON DEMAND RATHER THAN CACHED, and called once per compile by the worker. Caching it
    /// would pay the print for every program including the ones nobody clicks into, and the caller
    /// already knows how often it wants one.
    ///
    /// INFALLIBLE. `LinkIndex::build` is total over a declined λ leg, which yields empty columns rather than an
    /// error — the same shape `SourceMap::build_base` already has. There is nothing here for a caller to handle.
    pub fn base_link_index(&self, byte_budget: usize) -> LinkIndex {
        LinkIndex::build(self.initial_lambda.as_ref(), None, &self.map, byte_budget, MAX_PRINT_DEPTH)
    }

    /// The step-0 link index for the default compile legs, reusing `base_link_index` and the default
    /// legs' pre-encoded owner tables without rebuilding any map. Infallible, as that is: a declined leg's table is
    /// empty.
    pub fn link_index(&self, byte_budget: usize) -> LinkIndex {
        let mut index = self.base_link_index(byte_budget);
        if let Some(key) = &self.default_tm_key {
            index.tm_owner = self.tm_owner_for(key).to_vec();
        }
        if let Some(key) = &self.default_rxm_key {
            index.rxm_owner = self.rxm_owner_for(key).to_vec();
        }
        index
    }

    #[cfg(test)]
    fn default_tm_entry(&self) -> Option<&TmEntry> {
        self.tm_legs.get(self.default_tm_key.as_deref()?)
    }

    #[cfg(test)]
    fn default_rxm_entry(&self) -> Option<&RxmEntry> {
        self.rxm_legs.get(self.default_rxm_key.as_deref()?)
    }
}

#[cfg(test)]
mod tests {
    use redextape_core::trace::RxmCap;
    use redextape_core::viewmodel::TapeRun;

    use super::*;
    use crate::tm_leg::overflowed_at;
    use redextape_core::tm::EncodingKind;

    /// From `three_way_oracle.rs`'s `LAMBDA_LIMITATION_DEMOS` — the corpus of programs the λ backend
    /// refuses and the TM backend runs. Copied rather than imported: integration tests are separate
    /// crates and this is a different crate again.
    const LAMBDA_DECLINES: &str = "let mut n = 1; fn apply0(g) { g(0) } let f = |x| x + n; n = 10; apply0(f)";

    /// The same fixture `redextape-cli/src/run.rs`'s tests use: 64 levels of self-sharing, 65
    /// allocations, 2^64 logical nodes — small enough to build here, but far too large for
    /// `format_value_capped` to walk within `MAX_PRINT_NODES`. Never printed uncapped: every
    /// test below drives it through `decoded_value`/`decoded_of`/`decoded_or_undecodable`,
    /// the capped seams.
    fn tiny_but_logically_enormous_dag() -> redextape_core::value::Value {
        use redextape_core::value::Value;
        let mut v = Value::Cons(Rc::new(Value::Nat(1)), Rc::new(Value::Nil));
        for _ in 0..64 {
            let shared = Rc::new(v);
            v = Value::Cons(Rc::clone(&shared), Rc::new(Value::Cons(shared, Rc::new(Value::Nil))));
        }
        v
    }

    #[test]
    fn a_clean_program_compiles_to_a_session_with_no_diagnostics() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
        assert!(c.session.is_some());
    }

    #[test]
    fn a_malformed_program_yields_diagnostics_and_no_session() {
        let c = Session::compile("let x = ;", EncodingKind::Unary);
        assert!(!c.diagnostics.is_empty(), "a parse error must be reported");
        assert!(c.session.is_none(), "no session for a program that does not analyze");
    }

    /// Both legs declining is a NORMAL outcome, not an error. A closure that captures a `let mut` is
    /// refused by the λ backend and runs fine on the TM, and a TM-only session is the correct result
    /// rather than a failure.
    #[test]
    fn a_lambda_limitation_program_still_produces_a_tm_only_session() {
        let c = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
        let s = c.session.expect("the TM leg handles this program");
        assert!(s.lambda.is_err(), "the λ backend declines a closure over a `let mut`");
        assert!(s.default_tm_entry().expect("default tm").tm.is_ok(), "the TM backend does not");
    }

    // --- the λ leg ----------------------------------------------------------------------------

    #[test]
    fn stepping_the_lambda_leg_advances_its_state_and_stops_at_the_end() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let before = s.lambda_state(usize::MAX).expect("λ available").step;
        assert!(s.step_lambda().expect("λ available"), "this program takes at least one step");
        assert!(s.lambda_state(usize::MAX).expect("λ available").step > before);

        while s.step_lambda().unwrap_or(false) {}
        assert!(!s.step_lambda().expect("λ available"), "a finished run keeps reporting false");
    }

    #[test]
    fn a_declined_lambda_leg_reports_why_and_refuses_its_methods() {
        let s = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("TM handles it");
        assert!(!s.lambda_status().available);
        assert!(!s.lambda_status().reason.is_empty(), "the reason is the payload the UI needs");
        assert!(s.lambda_status().node.is_some(), "the refusal names a Core node for the source pane");
        assert_eq!(s.lambda_state(usize::MAX), Err(SessionError::LambdaAbsent), "no state without a leg");
        assert_eq!(s.lambda_tree(0, usize::MAX).err(), Some(SessionError::LambdaAbsent));
    }

    /// `step_lambda() == false` is the SAME answer for three different endings, and only one of them
    /// can be continued. This is the test that `run` tells them apart — without it `raise_lambda_cap`
    /// is API nothing can correctly decide to call.
    #[test]
    fn the_lambda_run_status_separates_finished_from_capped_from_depth_refused() {
        // Running, then Ended.
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.lambda_status().run, Some(RunStatus::Running), "a fresh cursor has not ended");
        while s.step_lambda().expect("λ available") {}
        assert_eq!(s.lambda_status().run, Some(RunStatus::Ended), "a normalized run has ended, not capped");

        // Capped — and raising the cap really does return it to Running.
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(1);
        while s.step_lambda().expect("λ available") {}
        assert_eq!(s.lambda_status().run, Some(RunStatus::Capped), "a spent budget is Capped, not Ended");
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert_eq!(s.lambda_status().run, Some(RunStatus::Running), "continuing is honest here");

        // DepthRefused — a Church numeral is a spine as deep as its value, so two literals that each lower
        // well inside `reduce::MAX_TERM_DEPTH` (3,000) sum to a term the reducer refuses to recurse over. It is
        // NOT `Capped`: raising the cap cannot make a term shallower, and the status must not invite
        // the caller to try.
        let mut s = Session::compile("let x = 1500; x + 1501", EncodingKind::Unary).session.expect("compiles");
        while s.step_lambda().expect("λ available") {}
        assert_eq!(
            s.lambda_status().run,
            Some(RunStatus::DepthRefused),
            "a term past MAX_TERM_DEPTH must not be reported as continuable"
        );
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert_eq!(
            s.lambda_status().run,
            Some(RunStatus::DepthRefused),
            "and raising the cap must not appear to have helped"
        );
    }

    /// A literal past the print cap must yield a BOUNDED print rather than an unbounded walk. Natively
    /// there is stack enough for either, so this pins the cap's arithmetic, not its safety — the
    /// browser tests are what pin the safety.
    #[test]
    fn a_literal_past_the_print_cap_prints_bounded() {
        let src = format!("let x = {}; x + 1", MAX_PRINT_DEPTH + 200);
        let c = Session::compile(&src, EncodingKind::Unary);
        let s = c.session.expect("a large literal still compiles");
        let st = s.lambda_state(65_536).expect("λ leg present");
        // Depth, not bytes: this term prints small (well under the 65,536-byte budget) and is cut only
        // because it is deeper than `MAX_PRINT_DEPTH` — the exact case `Cut` exists to name.
        assert_eq!(st.cut, Some(lambda::Cut::Depth), "a term deeper than MAX_PRINT_DEPTH must report a depth cut");

        let shallow = Session::compile("let x = 40; x + 1", EncodingKind::Unary).session.expect("compiles");
        let ok = shallow.lambda_state(65_536).expect("λ leg present");
        assert!(ok.cut.is_none(), "a shallow term must still print whole");
    }

    #[test]
    fn the_tm_run_status_separates_running_from_halted() {
        let mut s = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.tm_status().run, Some(RunStatus::Running));
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended), "a halted machine has ended, not capped");
    }

    /// A declined leg has no run to report on, so `run` is `None` rather than a made-up `Ended`.
    #[test]
    fn a_declined_leg_reports_no_run_status_at_all() {
        let s = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("TM handles it");
        assert_eq!(s.lambda_status().run, None, "there is no λ run to have a status");
        assert_eq!(s.tm_status().run, Some(RunStatus::Running), "the TM leg is unaffected");
    }

    /// `Display` is the ONLY wording JavaScript ever sees — every `throw` from the shell goes through
    /// it — and nothing else in this suite exercises it.
    #[test]
    fn every_session_error_says_what_went_wrong() {
        assert!(SessionError::LambdaAbsent.to_string().contains("lambdaStatus"), "point the caller at the reason");
        assert!(SessionError::TmAbsent.to_string().contains("tmStatus"));
        assert!(SessionError::RxmAbsent.to_string().contains("rxmStatus"));
        let msg = SessionError::NoSuchTape { tape: 9, tapes: 5 }.to_string();
        assert!(msg.contains('9') && msg.contains('5'), "name both the index asked for and the count: {msg}");
    }

    /// A key no leg is under is the caller's mistake, not the program's: both programs here lower, or say why not under
    /// their own key, so an error that said they have no leg would be false.
    #[test]
    fn a_key_no_leg_is_under_is_named_rather_than_the_program_blamed() {
        let mut s = Session::compile("1 + 2", EncodingKind::Unary).session.expect("compiles");
        let rxm = s.ensure_rxm_for(View::Rxm, "-O2").expect("valid flags");
        let tm = s.ensure_tm("-O2 --encoding binary").expect("valid flags");
        assert_eq!((s.step_rxm_for(&rxm), s.step_tm_for(&tm)), (Ok(true), Ok(true)), "both legs run before the drop");
        s.drop_rxm(&rxm);
        s.drop_tm(&tm);
        for key in [rxm.as_str(), "rxm:3f", tm.as_str(), "nonsense"] {
            let rxm_errors = [
                s.rxm_compile_capped_for(key).map(drop),
                s.rxm_program_for(key).map(drop),
                s.rxm_state_for(key, RXM_WHOLE).map(drop),
                s.rxm_value_for(key).map(drop),
                s.step_rxm_for(key).map(drop),
                s.raise_rxm_cap_for(key, 1),
                s.rewind_rxm_for(key),
            ];
            for error in rxm_errors {
                let said = error.expect_err("no rxm leg is under this key").to_string();
                assert_eq!(said, format!("no rxm leg for key {key}"));
                assert_eq!(s.rxm_status_for(key).reason, said, "the status says the same");
            }
            let tm_errors = [
                s.tm_compile_capped_for(key).map(drop),
                s.tm_program_for(key).map(drop),
                s.tm_state_for(key, 1).map(drop),
                s.tape_slice_for(key, 0, 0, 1).map(drop),
                s.tm_value_for(key).map(drop),
                s.step_tm_for(key).map(drop),
                s.raise_tm_cap_for(key, 1, 1),
                s.rewind_tm_for(key),
            ];
            for error in tm_errors {
                let said = error.expect_err("no TM leg is under this key").to_string();
                assert_eq!(said, format!("no TM leg for key {key}"));
                assert_eq!(s.tm_status_for(key).reason, said, "the status says the same");
            }
        }

        let mut refused = Session::compile(&format!("[{}]", vec!["1"; 2048].join(", ")), EncodingKind::Unary)
            .session
            .expect("a refusal is a session");
        let rxm = refused.ensure_rxm_for(View::Rxm, "").expect("valid flags");
        let tm = refused.ensure_tm("").expect("valid flags");
        assert_eq!(refused.step_rxm_for(&rxm), Err(SessionError::RxmAbsent), "a refused program's own key");
        assert_eq!(refused.step_tm_for(&tm), Err(SessionError::TmAbsent), "a refused program's own key");
    }

    /// `TmDecline::Overflow` is the arm reached when NO width up to the ceiling fits a value — a
    /// counter that runs away is the cheap way there, and it is distinct from `Lower`/`TooLarge`.
    #[test]
    fn a_value_that_fits_no_width_declines_the_tm_leg_as_overflow() {
        let c = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "the program is well-formed; only the encoding refuses it");
        let s = c.session.expect("a declined TM leg is still a session");
        assert_eq!(
            s.default_tm_entry().expect("default tm").tm.as_ref().err(),
            Some(&TmDecline::Overflow),
            "the encoding, not the lowering, refused"
        );
        let st = s.tm_status();
        assert!(!st.available);
        assert!(st.reason.contains("width"), "the reason must name what overflowed: {}", st.reason);
    }

    /// An available leg reports available with nothing to explain — the other half of the status
    /// contract, which the declining test alone cannot pin.
    #[test]
    fn an_available_lambda_leg_has_no_reason_to_give() {
        let s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let st = s.lambda_status();
        assert!(st.available);
        assert!(st.reason.is_empty());
        assert_eq!(st.node, None);
    }

    #[test]
    fn raising_the_lambda_cap_lets_a_capped_run_continue() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(1); // test-only helper
        while s.step_lambda().unwrap_or(false) {}
        let stalled = s.lambda_state(usize::MAX).expect("λ available").step;
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert!(s.step_lambda().expect("λ available"), "raising the cap must let it proceed");
        assert!(s.lambda_state(usize::MAX).expect("λ available").step > stalled);
    }

    /// THE LOAD-BEARING DISTINCTION OF THIS METHOD. A spent CHUNK budget leaves the run `Running`; only
    /// the cursor's own cap yields `Capped`. Getting it backwards puts a "continue" affordance on a run
    /// that has merely paused, and withholds it from the one run that can actually continue.
    #[test]
    fn a_spent_chunk_budget_is_running_not_capped() {
        let c = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");

        // 3 of the 7 β-steps this program takes.
        assert_eq!(s.run_lambda(3).expect("λ leg is present"), RunStatus::Running);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 3, "the chunk ran exactly its budget");

        assert_eq!(s.run_lambda(3).expect("present"), RunStatus::Running);
        assert_eq!(s.run_lambda(3).expect("present"), RunStatus::Ended, "the 7th step ends it mid-chunk");
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 7);
    }

    /// A budget larger than the run reaches the end in one call, which is the shape a caller uses when it
    /// does not care about progress.
    #[test]
    fn a_budget_larger_than_the_run_ends_it_in_one_call() {
        let c = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 7);
    }

    /// The cursor's OWN cap is what produces `Capped`, and it must not be confused with a chunk budget
    /// that happens to be the same size.
    #[test]
    fn the_cursors_cap_yields_capped_not_running() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        s.cap_lambda_at(3);
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Capped, "the CURSOR ran out, not the chunk");
    }

    /// A run that has already ended stays ended and takes no further steps, however large the budget.
    #[test]
    fn running_an_ended_cursor_is_a_no_op() {
        let c = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 7, "no step was taken after the end");
    }

    /// A zero budget is a legitimate call — a caller polling status without advancing — and must not be
    /// mistaken for an ended run.
    #[test]
    fn a_zero_budget_advances_nothing_and_reports_running() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.run_lambda(0).expect("present"), RunStatus::Running);
        assert_eq!(s.lambda_state(1_000_000).expect("present").step, 0);
    }

    /// **A DEPTH REFUSAL MUST SURVIVE `run_lambda` AS ITSELF, NEVER AS `Capped`.** `step_lambda`'s test
    /// cannot see this: `run_lambda` reaches its answer by a different route — one `lambda_run_status`
    /// read of the cursor after the chunk rather than one per step — so folding the two together here
    /// would leave that test green. `Capped` is the only status for which "continue" is an honest offer,
    /// and this is the one run that provably cannot take it.
    #[test]
    fn run_lambda_reports_a_depth_refusal_as_itself_not_as_capped() {
        // A Church numeral is a spine as deep as its value, so two literals that each lower well inside
        // `reduce::MAX_TERM_DEPTH` (3,000) sum to a term the reducer refuses to recurse over.
        let mut s = Session::compile("let x = 1500; x + 1501", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(
            s.run_lambda(1_000_000).expect("λ leg present"),
            RunStatus::DepthRefused,
            "a term past MAX_TERM_DEPTH must not be reported as continuable"
        );

        // And raising the cap must not appear to have helped — extending a budget cannot make a term
        // shallower. `LambdaCursor::raise_cap` refuses to clear the depth latch, and this is that
        // guarantee re-checked at the boundary, through the method a renderer's run loop calls.
        s.raise_lambda_cap(1_000_000).expect("λ available");
        assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::DepthRefused);
    }

    /// A function result reads as one opaque `<fn>` on the λ and TM legs, as `redextape run` prints it under
    /// `--backend reference` and `--backend tm`: a function is a value, and the one thing every leg can say of it
    /// is that it is one. The λ leg does not print its normal form here, as `run --backend lambda` does: the λ
    /// view and the inspector already show the term, and the readout's strip leaves it out.
    ///
    /// `|x| x + 1` types as `Fun([Int], Int)` and both backends lower it and run it to an end. The availability
    /// assertions are load-bearing: against a program either backend refused, this test would pass while
    /// exercising nothing.
    #[test]
    fn a_function_valued_program_reads_as_fn_on_the_lambda_and_tm_legs() {
        let mut s = Session::compile("|x| x + 1", EncodingKind::Unary).session.expect("compiles");
        assert!(matches!(s.ty, redextape_core::ty::Ty::Fun(..)), "the fixture's top-level type is {:?}", s.ty);
        let fun = Decoded::Value { text: "<fn>".into() };

        assert!(s.lambda_status().available, "the λ backend lowers this — against a decline this proves nothing");
        assert_eq!(
            s.run_lambda(1_000_000).expect("λ leg present"),
            RunStatus::Ended,
            "and reduces it to a normal form"
        );
        assert_eq!(s.lambda_value(), Ok(fun.clone()), "a normal form of a function type reads as `<fn>`");

        assert!(s.tm_status().available, "the TM backend lowers and runs it too");
        assert_eq!(s.tm_value(), Ok(fun), "and so do its halted tapes");
    }

    /// A list of lists of functions, with an empty inner list, reads the same on the λ, rxm and TM legs, as the
    /// reference prints it: every function a `<fn>`, every list its own brackets. λ nests Scott lists, and the rxm
    /// and TM decodes memoize a list per pointer and type, so the empty middle list and the two lengths are each a place a leg
    /// could read differently.
    #[test]
    fn a_nested_list_of_functions_reads_the_same_on_three_legs() {
        let mut s =
            Session::compile("[[|x| x], [], [|y| y + 1, |z| z]]", EncodingKind::Binary).session.expect("compiles");
        let want = Decoded::Value { text: "[[<fn>], [], [<fn>, <fn>]]".into() };
        assert_eq!(s.evaluate(), want, "the reference's print");
        assert_eq!(s.run_lambda(10_000_000).expect("λ leg present"), RunStatus::Ended);
        assert_eq!(s.lambda_value(), Ok(want.clone()), "λ");
        assert_eq!(s.rxm_value(), Ok(want.clone()), "rxm");
        assert_eq!(s.tm_value(), Ok(want), "TM");
    }

    /// Strings and characters read as their literals on all four legs under Binary, which holds every
    /// code point: the reference's `evaluate`, `lambda_value`, `rxm_value` and `tm_value` each print by the
    /// program's type, since a value is only the numbers.
    #[test]
    fn strings_and_chars_read_as_their_literals_on_four_legs() {
        for (src, text) in [
            ("\"hi\"", "\"hi\""),
            ("'\\''", "'\\''"),
            ("chars(\"Ab\")", "['A', 'b']"),
            ("[\"a\", \"\"]", "[\"a\", \"\"]"),
            ("string(['\\t', '\"'])", "\"\\t\\\"\""),
            ("code('a')", "97"),
        ] {
            let mut s = Session::compile(src, EncodingKind::Binary).session.expect("compiles");
            let want = Decoded::Value { text: text.into() };
            assert_eq!(s.evaluate(), want, "{src}: the reference's print");
            assert_eq!(s.run_lambda(10_000_000).expect("λ leg present"), RunStatus::Ended, "{src}");
            assert_eq!(s.lambda_value(), Ok(want.clone()), "{src}: λ");
            assert_eq!(s.rxm_value(), Ok(want.clone()), "{src}: rxm");
            assert_eq!(s.tm_value(), Ok(want), "{src}: TM");
        }
    }

    /// An absent λ leg throws rather than aborting, the same as every other λ method.
    #[test]
    fn run_lambda_on_an_absent_leg_is_an_error() {
        let c = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary);
        let mut s = c.session.expect("the TM leg handles this program");
        assert_eq!(s.run_lambda(10), Err(SessionError::LambdaAbsent));
    }

    const FACT3: &str = "fn fact(n) { if n == 0 { 1 } else { n * fact(n - 1) } } fact(3)";

    fn tree(at: &TreeAt) -> &LambdaTree {
        match &at.answer {
            TreeAnswer::Tree(t) => t,
            TreeAnswer::Refused { nodes } => panic!("refused a {nodes}-node term"),
        }
    }

    /// A past step is rebuilt, not approximated: stepping 600 then asking for 300 answers exactly the
    /// tree a session stepped straight to 300 answers — across a checkpoint boundary, so by replay.
    #[test]
    fn a_tree_for_a_past_step_is_the_tree_that_step_had() {
        let mut far = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..600 {
            assert!(far.step_lambda().expect("λ available"));
        }
        let mut near = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..300 {
            assert!(near.step_lambda().expect("λ available"));
        }
        let past = far.lambda_tree(300, usize::MAX).expect("λ available");
        let live = near.lambda_tree(300, usize::MAX).expect("λ available");
        assert_eq!((past.step, &past.answer), (300, &live.answer));
    }

    /// `run_lambda` advances through the same checkpointed step as `step_lambda`, so a run driven in
    /// chunks rebuilds its past steps too.
    #[test]
    fn a_chunked_run_rebuilds_its_past_steps_too() {
        let mut chunked = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(chunked.run_lambda(700).expect("λ available"), RunStatus::Running);
        let mut stepped = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..513 {
            assert!(stepped.step_lambda().expect("λ available"));
        }
        assert_eq!(
            chunked.lambda_tree(513, usize::MAX).expect("λ available").answer,
            stepped.lambda_tree(513, usize::MAX).expect("λ available").answer
        );
    }

    /// Both ways a λ leg advances take checkpoints — `step_lambda` one step at a time and `run_lambda`
    /// in chunks — which no answer-comparing test can see, because a missed checkpoint only costs replay.
    #[test]
    fn both_advance_paths_take_checkpoints() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.run_lambda(300).expect("λ available"), RunStatus::Running);
        for _ in 0..300 {
            assert!(s.step_lambda().expect("λ available"));
        }
        let leg = s.lambda.as_ref().expect("λ available");
        assert_eq!(leg.marks.saved_steps(), vec![0, 256, 512]);
    }

    /// A step the run has not reached is clamped to where it has, and the answer says which step it is.
    #[test]
    fn a_tree_past_the_live_step_answers_the_live_step() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        for _ in 0..10 {
            assert!(s.step_lambda().expect("λ available"));
        }
        assert_eq!(
            s.lambda_tree(20, usize::MAX).expect("λ available").step,
            10,
            "a step inside the run, not yet reached"
        );
        assert_eq!(s.lambda_tree(1_000_000, usize::MAX).expect("λ available").step, 10, "a step past the run's end");
    }

    /// Step 0 carries `node_to_lambda`'s links; every later step carries exactly its owner tags — the tree
    /// built with no links at all. Checked at every step of the run, because a step-0 path stops resolving
    /// once the root redex is contracted, and a sabotage that leaked the links past step 0 shows only
    /// at a step where some path still lands.
    #[test]
    fn only_step_zero_carries_the_path_links() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        let zero = s.lambda_tree(0, usize::MAX).expect("λ available");
        let placed: std::collections::BTreeSet<_> = s.map.node_to_lambda.keys().copied().collect();
        let linked: std::collections::BTreeSet<_> = tree(&zero).link.iter().copied().collect();
        assert!(placed.iter().all(|id| linked.contains(id)), "every construct the map places links at step 0");
        let mut k = 0;
        while s.step_lambda().expect("λ available") {
            k += 1;
            let leg = s.lambda.as_ref().expect("λ available");
            let tags_only = LambdaTree::build(leg.cursor.term(), leg.cursor.last_redex(), &BTreeMap::new(), usize::MAX);
            assert_eq!(s.lambda_tree(k, usize::MAX).expect("λ available").answer, tags_only, "step {k}");
        }
    }

    /// A cap raised after a checkpoint was taken does not strand it: the replay lifts the clone's cap.
    #[test]
    fn a_raised_cap_does_not_strand_a_checkpoint() {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(3);
        while s.step_lambda().expect("λ available") {}
        s.raise_lambda_cap(1_000_000).expect("λ available");
        for _ in 0..20 {
            assert!(s.step_lambda().expect("λ available"));
        }
        assert_eq!(s.lambda_tree(15, usize::MAX).expect("λ available").step, 15);
    }

    /// FACT3 capped at 600 and stepped to its cap, which holds checkpoints at 0, 256 and 512.
    fn fact3_at_its_600_cap() -> Session {
        let mut s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        s.cap_lambda_at(600);
        while s.step_lambda().expect("λ available") {}
        s
    }

    fn saved_and_floor(s: &Session) -> (Vec<u64>, u64) {
        let marks = &s.lambda.as_ref().expect("λ available").marks;
        (marks.saved_steps(), marks.floor())
    }

    /// FACT3 stepped 50 past its 600 cap raised by 100, handed to `between`, rewound, and recorded again beside a
    /// fresh build capped at 600: the two record alike, and a tree below anything `between` forgot matches.
    fn rewound_and_recorded_again(between: impl FnOnce(&mut Session)) -> Session {
        let mut s = fact3_at_its_600_cap();
        s.raise_lambda_cap(100).expect("λ available");
        for _ in 0..50 {
            assert!(s.step_lambda().expect("λ available"));
        }
        between(&mut s);
        s.rewind_lambda().expect("λ available");
        assert_eq!(saved_and_floor(&s), (vec![0], 0));
        let mut fresh = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        fresh.cap_lambda_at(600);
        let frame = |s: &Session| s.lambda_state(512).expect("λ available");
        let step = |s: &mut Session| s.step_lambda().expect("λ available");
        let (a, b) = (frames_to_end(&mut s, frame, step), frames_to_end(&mut fresh, frame, step));
        assert_eq!(a.len(), 601);
        assert_eq!(a, b);
        assert_eq!(saved_and_floor(&s), saved_and_floor(&fresh));
        assert_eq!(s.lambda_status(), fresh.lambda_status());
        let (x, y) = (s.lambda_tree(300, usize::MAX), fresh.lambda_tree(300, usize::MAX));
        let (x, y) = (x.expect("λ available"), y.expect("λ available"));
        assert_eq!((x.step, &x.answer), (300, &y.answer));
        s
    }

    #[test]
    fn forget_lambda_before_keeps_step_zero_and_from_the_last_at_or_before() {
        let mut s = fact3_at_its_600_cap();
        s.forget_lambda_before(520).expect("λ available");
        assert_eq!(saved_and_floor(&s), (vec![0, 512], 512));
    }

    /// No checkpoint a step from the floor on needs is gone: each tree there is the one a session that forgot
    /// nothing builds.
    #[test]
    fn a_tree_from_the_floor_on_is_the_one_built_without_forgetting() {
        let mut s = fact3_at_its_600_cap();
        s.forget_lambda_before(520).expect("λ available");
        let whole = fact3_at_its_600_cap();
        for step in [512, 520, 599, 600] {
            let (a, b) = (s.lambda_tree(step, usize::MAX), whole.lambda_tree(step, usize::MAX));
            let (a, b) = (a.expect("λ available"), b.expect("λ available"));
            assert_eq!((a.step, &a.answer), (step, &b.answer), "step {step}");
        }
    }

    /// A step after 0 and before the floor is answered at the floor, under the floor's number, rather than by a
    /// replay from step 0; step 0 keeps its checkpoint and answers itself.
    #[test]
    fn a_tree_before_the_floor_is_answered_at_the_floor() {
        let mut s = fact3_at_its_600_cap();
        s.forget_lambda_before(520).expect("λ available");
        let at = |step| s.lambda_tree(step, usize::MAX).expect("λ available");
        let (before, floor) = (at(300), at(512));
        assert_eq!((before.step, &before.answer), (512, &floor.answer));
        assert_eq!(at(0).step, 0);
    }

    /// A rewind after forgetting drops the raised cap and puts the floor back to 0, and the run it records again
    /// matches a fresh build's, below the old floor too.
    #[test]
    fn a_rewind_after_forgetting_records_what_a_fresh_build_does() {
        rewound_and_recorded_again(|s| {
            s.forget_lambda_before(520).expect("λ available");
            assert_eq!(saved_and_floor(s), (vec![0, 512], 512));
        });
    }

    #[test]
    fn a_tree_over_budget_is_refused_with_its_size() {
        let s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        let at = s.lambda_tree(0, 1).expect("λ available");
        assert!(matches!(at.answer, TreeAnswer::Refused { nodes } if nodes > 1), "{:?}", at.answer);
        assert_eq!(
            Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("TM").lambda_tree(0, 1).err(),
            Some(SessionError::LambdaAbsent)
        );
    }

    // --- the rewind ---------------------------------------------------------------------------

    /// Every frame `step` takes `s` through from where it stands to its end, its first frame included: what a
    /// view records of a leg.
    fn frames_to_end<S, F>(s: &mut S, frame: impl Fn(&S) -> F, step: impl Fn(&mut S) -> bool) -> Vec<F> {
        let mut out = vec![frame(s)];
        while step(s) {
            out.push(frame(s));
        }
        out
    }

    /// The rewind drops a raised cap, the step cap or the cells cap: the leg records what a fresh build does, to the
    /// cap compile ran under. `let xs: List<Nat> = [1, 2, 3]; xs` reaches 45 cells long before the step cap, so there the cells cap stops it.
    #[test]
    fn a_rewound_tm_leg_records_what_a_fresh_one_does() {
        let by_steps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let by_cells = tm::TmCaps { steps: tm::TM_DEFAULT_CAPS.steps, cells: 45 };
        for (caps, (extra_steps, extra_cells), frames) in [(by_steps, (5, 0), 11), (by_cells, (0, 1), 264)] {
            let compile = || {
                Session::compile_with_caps(
                    Language::Redextape,
                    Options::default(),
                    "let xs: List<Nat> = [1, 2, 3]; xs",
                    EncodingKind::Unary,
                    None,
                    caps,
                    tm::rxm::DEFAULT_CAPS,
                )
                .session
                .expect("compiles")
            };
            let mut s = compile();
            while s.step_tm().expect("TM available") {}
            s.raise_tm_cap(extra_steps, extra_cells).expect("TM available");
            for _ in 0..3 {
                assert!(s.step_tm().expect("TM available"), "{caps:?}");
            }
            s.rewind_tm().expect("TM available");
            let mut fresh = compile();
            let frame = |s: &Session| s.tm_state(40).expect("TM available");
            let step = |s: &mut Session| s.step_tm().expect("TM available");
            let (a, b) = (frames_to_end(&mut s, frame, step), frames_to_end(&mut fresh, frame, step));
            assert_eq!(a.len(), frames, "{caps:?}");
            assert_eq!(a, b, "{caps:?}");
            assert_eq!(s.tm_status(), fresh.tm_status(), "{caps:?}");
        }
    }

    /// The rxm leg's rewind drops a raised cap too, and records what a fresh build does.
    #[test]
    fn a_rewound_rxm_leg_records_what_a_fresh_one_does() {
        let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
        let compile = || {
            Session::compile_with_caps(
                Language::Redextape,
                Options::default(),
                "[1, 2, 3]",
                EncodingKind::Unary,
                None,
                tm::TM_DEFAULT_CAPS,
                caps,
            )
            .session
            .expect("compiles")
        };
        let mut s = compile();
        while s.step_rxm().expect("rxm available") {}
        s.raise_rxm_cap(5).expect("rxm available");
        assert!(s.step_rxm().expect("rxm available"));
        s.rewind_rxm().expect("rxm available");
        let mut fresh = compile();
        let frame = |s: &Session| s.rxm_state(RXM_WHOLE).expect("rxm available");
        let step = |s: &mut Session| s.step_rxm().expect("rxm available");
        let (a, b) = (frames_to_end(&mut s, frame, step), frames_to_end(&mut fresh, frame, step));
        assert_eq!(a.len(), 4);
        assert_eq!(a, b);
        assert_eq!(s.rxm_status(), fresh.rxm_status());
        assert_eq!(s.rxm_value(), fresh.rxm_value());
    }

    /// The rxm rewind leaves `end` as compile's run left it: a run that halted keeps its value while the
    /// cursor records from step 0 again, as a fresh build's does.
    #[test]
    fn a_rewound_rxm_leg_keeps_the_value_compile_s_run_ended_with() {
        let compile = || Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        let mut s = compile();
        assert!(s.step_rxm().expect("rxm available"));
        s.rewind_rxm().expect("rxm available");
        assert_eq!(s.rxm_state(RXM_WHOLE).expect("rxm available").step, 0);
        let value = Ok(Decoded::Value { text: "[1, 2, 3]".to_string() });
        assert_eq!(s.rxm_value(), value);
        assert_eq!(compile().rxm_value(), value);
    }

    /// The rxm leg's twin of the TM leg's raised-cap length: once a raised cap carries the cursor to its end, a
    /// halt or a fault, `total_steps` is that run's length, the count an uncapped compile reports, beside the value
    /// read off it.
    #[test]
    fn an_rxm_run_carried_to_a_halt_by_a_raised_cap_reports_its_own_length() {
        for src in ["[1, 2, 3]", "head(tail(tail(tail([1, 2, 3]))))"] {
            let whole = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
            let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
            let mut s = Session::compile_with_caps(
                Language::Redextape,
                Options::default(),
                src,
                EncodingKind::Unary,
                None,
                tm::TM_DEFAULT_CAPS,
                caps,
            )
            .session
            .expect("compiles");
            assert_eq!(s.rxm_status().total_steps, Some(3), "the premise: compile's run stopped at the cap: {src}");

            while s.step_rxm().expect("rxm available") {}
            s.raise_rxm_cap(1_000).expect("rxm available");
            while s.step_rxm().expect("rxm available") {}
            assert_eq!(s.rxm_status().run, Some(RunStatus::Ended), "{src}");
            assert_eq!(s.rxm_value(), whole.rxm_value(), "the premise: the cursor ended as compile's run did: {src}");
            assert!(whole.rxm_status().total_steps > Some(3), "the premise: the whole run outlasts the cap: {src}");
            assert_eq!(s.rxm_status().total_steps, whole.rxm_status().total_steps, "{src}");
        }
        let faulted = Session::compile("head(tail(tail(tail([1, 2, 3]))))", EncodingKind::Unary).session;
        let value = faulted.expect("compiles").rxm_value();
        assert!(matches!(value, Ok(Decoded::Fault { .. })), "the premise: the second program faults: {value:?}");
    }

    /// The rxm leg's twin of the TM leg's raised cap that stops short again: `total_steps` is how far the run has
    /// gone, at the new cap or mid-recording, and `compile`'s count again once rewound.
    #[test]
    fn an_rxm_run_a_raised_cap_stops_short_again_reports_how_far_it_has_gone() {
        for src in ["[1, 2, 3]", "head(tail(tail(tail([1, 2, 3]))))"] {
            let whole = Session::compile(src, EncodingKind::Unary).session.expect("compiles").rxm_status();
            let caps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
            let mut s = Session::compile_with_caps(
                Language::Redextape,
                Options::default(),
                src,
                EncodingKind::Unary,
                None,
                tm::TM_DEFAULT_CAPS,
                caps,
            )
            .session
            .expect("compiles");
            assert!(whole.total_steps > Some(6), "the premise: no raise below reaches the run's end: {src}");

            while s.step_rxm().expect("rxm available") {}
            s.raise_rxm_cap(2).expect("rxm available");
            while s.step_rxm().expect("rxm available") {}
            let st = s.rxm_status();
            assert_eq!((st.run, st.cap), (Some(RunStatus::Capped), Some(RxmCap::Steps)), "{src}");
            assert_eq!(st.total_steps, Some(5), "stopped at the raised cap: {src}");

            s.raise_rxm_cap(2).expect("rxm available");
            assert!(s.step_rxm().expect("rxm available"), "the premise: one step short of the new cap: {src}");
            assert_eq!(s.rxm_status().total_steps, Some(6), "mid-recording: {src}");

            s.rewind_rxm().expect("rxm available");
            assert_eq!(s.rxm_status().total_steps, Some(3), "rewound: {src}");
        }
    }

    /// The λ rewind drops the raised cap and every checkpoint past step 0, and the run it records again takes
    /// the same checkpoints a fresh one does: its past steps rebuild alike.
    #[test]
    fn a_rewound_lambda_leg_records_what_a_fresh_one_does() {
        let s = rewound_and_recorded_again(|s| assert_eq!(saved_and_floor(s), (vec![0, 256, 512], 0)));
        assert_eq!(saved_and_floor(&s).0, vec![0, 256, 512], "the run recorded again takes its checkpoints again");
    }

    /// An absent leg has no cursor to rewind: each rewind answers its leg's `Absent`, as `step_*` does, and so
    /// does each question about how compile's run of the leg ended.
    #[test]
    fn a_rewind_or_compile_capped_on_an_absent_leg_is_an_error() {
        let mut s = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary).session.expect("the TM leg handles it");
        assert_eq!(s.rewind_lambda(), Err(SessionError::LambdaAbsent));
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let mut s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        assert_eq!(s.rewind_tm(), Err(SessionError::TmAbsent));
        assert_eq!(s.rewind_rxm(), Err(SessionError::RxmAbsent));
        assert_eq!(s.tm_compile_capped(), Err(SessionError::TmAbsent));
        assert_eq!(s.rxm_compile_capped(), Err(SessionError::RxmAbsent));
    }

    /// A TM run `compile` stopped at a cap, the step cap or the cells cap, reached no final configuration, so its
    /// `total_steps` is where it stopped rather than the run's length; the same program under the default caps halts.
    #[test]
    fn a_capped_tm_compile_says_so() {
        let by_steps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let by_cells = tm::TmCaps { steps: tm::TM_DEFAULT_CAPS.steps, cells: 40 };
        for caps in [by_steps, by_cells] {
            let s = Session::compile_with_caps(
                Language::Redextape,
                Options::default(),
                "[1, 2, 3]",
                EncodingKind::Unary,
                None,
                caps,
                tm::rxm::DEFAULT_CAPS,
            )
            .session
            .expect("compiles");
            assert_eq!(s.tm_compile_capped(), Ok(true), "{caps:?}");
        }
        let s = Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.tm_compile_capped(), Ok(false));
    }

    /// Of the rxm run's ends, only the step cap is one a raise resumes, so only it makes `total_steps` a cap rather
    /// than the run's length. A halt is not capped, and neither is the stack, heap or memory cap each of
    /// `hard_cap_cases` stops at.
    #[test]
    fn a_step_capped_rxm_compile_says_so_and_no_other_cap_does() {
        let d = tm::rxm::DEFAULT_CAPS;
        assert_eq!(compile_rxm_capped("[1, 2, 3]", tm::rxm::Caps { steps: 3, ..d }).rxm_compile_capped(), Ok(true));
        assert_eq!(compile_rxm_capped("[1, 2, 3]", d).rxm_compile_capped(), Ok(false));
        for (src, caps, cap) in hard_cap_cases() {
            let s = compile_rxm_capped(src, caps);
            let end = s.default_rxm_entry().and_then(|e| e.leg.as_ref().ok()).map(|leg| &leg.end);
            assert!(
                matches!(end, Some(RxmEnd::Capped(c)) if *c == cap),
                "{cap:?}: the premise, compile's run stopped there"
            );
            assert_eq!(s.rxm_compile_capped(), Ok(false), "{cap:?}");
        }
    }

    // --- the TM leg ---------------------------------------------------------------------------

    #[test]
    fn the_machine_crosses_once_and_the_state_is_windowed() {
        let mut s = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let p = s.tm_program().expect("TM available");
        assert!(!p.states.is_empty());
        assert!(p.states.get(p.start as usize).is_some(), "the entry state must name a state that exists");
        assert_eq!(s.tm_status().width, p.width, "tmStatus and tmProgram must agree on the width");

        for _ in 0..50 {
            if !s.step_tm().expect("TM available") {
                break;
            }
        }
        let st = s.tm_state(3).expect("TM available");
        assert_eq!(st.window.len(), p.tapes);
        for w in &st.window {
            let cells = w.chars().count();
            assert!(cells <= 7, "radius 3 yields at most 7 cells, got {cells}");
        }
    }

    /// The slice must speak the same coordinates the window reports, or a scrolling renderer cannot
    /// relate the two. On every tape, since a tape of like cells reads the same a cell off.
    #[test]
    fn tape_slice_agrees_with_the_window_it_overlaps() {
        for (kind, src) in [(MachineKind::Unary, "let x: Nat = 40; x + 2"), (MachineKind::Symbolic, "[1, 2, 3, 4, 5]")]
        {
            let mut s = Session::compile(src, kind).session.expect("compiles");
            for _ in 0..50 {
                if !s.step_tm().expect("TM available") {
                    break;
                }
            }
            let st = s.tm_state(3).expect("TM available");
            assert!(
                st.window_start.iter().any(|&from| from > 0),
                "{kind:?}: the premise, a window past a tape's start"
            );
            for (tape, (window, from)) in st.window.iter().zip(&st.window_start).enumerate() {
                let shown: Vec<String> = match kind {
                    MachineKind::Unary | MachineKind::Binary => window.chars().map(String::from).collect(),
                    MachineKind::Symbolic => window.split(' ').map(String::from).collect(),
                };
                let got = s.tape_slice(tape, *from, from + shown.len()).expect("TM available");
                assert_eq!(got, shown, "{kind:?}: tape {tape}");
            }
        }
    }

    #[test]
    fn a_source_span_resolves_for_a_node_the_map_knows() {
        for &kind in MachineKind::ALL {
            let s = Session::compile("let x: Nat = 40; x + 2", kind).session.expect("compiles");
            let st = s.tm_state(1).expect("TM available");
            let node = st.source_node.expect("the first state is an instruction's");
            assert!(s.source_span(node).is_some(), "{kind:?}: a node the TM leg named must resolve in the source leg");
        }
    }

    #[test]
    fn an_out_of_range_tape_index_is_an_error_not_a_panic() {
        for &kind in MachineKind::ALL {
            let s = Session::compile("let x: Nat = 40; x + 2", kind).session.expect("compiles");
            let tapes = s.tm_program().expect("TM available").tapes;
            assert_eq!(
                s.tape_slice(9_999, 0, 10),
                Err(SessionError::NoSuchTape { tape: 9_999, tapes }),
                "{kind:?}: an absent tape must not index out of bounds"
            );
        }
    }

    /// Raising the TM cap is reachable and harmless on a run that already halted — it clears `HitCap`
    /// and nothing else, so a halted run stays halted rather than restarting.
    #[test]
    fn raising_the_tm_cap_leaves_a_halted_run_halted() {
        for &kind in MachineKind::ALL {
            let mut s = Session::compile("let x: Nat = 40; x + 2", kind).session.expect("compiles");
            while s.step_tm().unwrap_or(false) {}
            let ended = s.tm_state(0).expect("TM available").step;
            s.raise_tm_cap(1_000_000, 1_000_000).expect("TM available");
            assert!(!s.step_tm().expect("TM available"), "{kind:?}: a halted machine does not resume");
            assert_eq!(s.tm_state(0).expect("TM available").step, ended, "{kind:?}");
        }
    }

    /// What `s`'s default TM leg is made of, for a test whose premise no answer of the leg shows.
    fn char_leg(s: &Session) -> &CharLeg {
        match s.default_tm_entry().expect("default tm").tm.as_ref().expect("TM available") {
            TmLeg::Char(leg) => leg,
            TmLeg::Symbolic(_) => panic!("the default leg is a symbolic one"),
        }
    }

    /// The runs of HEAP cells the walk finds from `rr` where `key`'s cursor stands, whether or not a frame names them.
    fn tm_walk(s: &Session, key: &str) -> Vec<(usize, usize)> {
        match tm_leg(&s.tm_legs, key).expect("TM available").1 {
            TmLeg::Char(leg) => tm::result_heap_runs(leg.cursor.tapes(), &s.ty, &*leg.kind.at(tm::MIN_FIELD_WIDTH)),
            TmLeg::Symbolic(leg) => symbolic::result_heap_runs(leg.cursor.machine(), leg.cursor.tapes(), &s.ty),
        }
    }

    fn default_key(s: &Session) -> &str {
        s.default_tm_key.as_deref().expect("default tm")
    }

    /// How many of the heap's cells stand in `from..to` of HEAP: an `@` each on a char machine, and two numbers on the
    /// symbolic one.
    fn heap_cells(s: &Session, from: usize, to: usize) -> usize {
        match s.tm_program().expect("TM available").symbolic {
            None => s.tape_slice(tm::HEAP, from, to).expect("HEAP").iter().filter(|c| c.starts_with(tm::AT)).count(),
            Some(tapes) => {
                let heap = tapes.iter().position(|t| t.name == "heap").expect("a heap");
                s.tape_slice(heap, from, to).expect("HEAP").iter().filter(|c| *c != "_").count() / 2
            }
        }
    }

    /// The last two frames a recording of the TM run holds: one per `step_tm` that returned true, as the page's
    /// recorder takes them, so none after the call that finds the halt and returns false.
    fn last_tm_frames(s: &mut Session) -> (TmState, TmState) {
        let frame = |s: &Session| s.tm_state(0).expect("TM available");
        let (mut before, mut last) = (frame(s), frame(s));
        while s.step_tm().expect("TM available") {
            before = std::mem::replace(&mut last, frame(s));
        }
        (before, last)
    }

    /// The last frame a recording holds names the HEAP cells the result reaches, a list of lists' cells too, on
    /// every machine: five of the heap's seven cells, `[9]`'s and `cons`'s being garbage. A frame read after the
    /// halt is found names the same. The frame before it, and the last of a `nil` or a number, name none.
    #[test]
    fn a_halted_tm_frame_names_the_heap_cells_its_result_reaches() {
        for &kind in MachineKind::ALL {
            let mut s = Session::compile("tail(cons([9], [[1], [2, 3]]))", kind).session.expect("compiles");
            let (before, last) = last_tm_frames(&mut s);
            assert_eq!(before.result, None, "{kind:?}: not halted");
            let runs = last.result.expect("a list");
            assert_eq!(s.tm_state(0).expect("TM available").result.as_ref(), Some(&runs), "{kind:?}: after the halt");
            assert_eq!(runs.iter().map(|r| heap_cells(&s, r.from, r.to)).sum::<usize>(), 5, "{kind:?}: {runs:?}");
            assert_eq!(heap_cells(&s, 0, usize::MAX), 7, "{kind:?}");
            for src in ["tail(cons(1, nil))", "head(cons(7, nil))"] {
                let mut s = Session::compile(src, kind).session.expect("compiles");
                assert_eq!(last_tm_frames(&mut s).1.result, None, "{src} {kind:?}");
            }
        }
    }

    /// A String's cells are its result's, walked as a `List<Char>`'s, and a `List<String>`'s heads are lists:
    /// `["ab", ""]` reaches the two cells of `"ab"` and the outer list's two.
    #[test]
    fn a_halted_tm_frame_names_a_strings_heap_cells() {
        for &kind in MachineKind::ALL {
            for (src, cells) in [("\"12\"", 2), ("[\"12\", \"\"]", 4)] {
                let mut s = Session::compile(src, kind).session.expect("compiles");
                let runs = last_tm_frames(&mut s).1.result.expect("a string is a list");
                let lit: usize = runs.iter().map(|r| heap_cells(&s, r.from, r.to)).sum();
                assert_eq!(lit, cells, "{src} {kind:?}: {runs:?}");
            }
        }
    }

    /// **A CELL THE RESULT DOES NOT REACH SPLITS ITS RUNS**: `g`'s cell sits between the result's two on HEAP, so
    /// they are two runs of one cell each, apart.
    #[test]
    fn a_cell_the_result_does_not_reach_splits_its_heap_runs() {
        for &kind in MachineKind::ALL {
            let mut s =
                Session::compile("let xs = [1]; let g = [5]; cons(head(g), xs)", kind).session.expect("compiles");
            let runs = last_tm_frames(&mut s).1.result.expect("a list");
            assert_eq!(heap_cells(&s, 0, usize::MAX), 3, "{kind:?}: the premise, three cells");
            let lit: Vec<usize> = runs.iter().map(|r| heap_cells(&s, r.from, r.to)).collect();
            assert_eq!(lit, [1, 1], "{kind:?}: {runs:?}");
            assert!(runs[0].to < runs[1].from, "{kind:?}: apart, {runs:?}");
        }
    }

    /// A pinned width's run that halts in its overflow guard has no result, so its HEAP names no cells, though
    /// `rr` holds `one`'s list when the sum outgrows the width, a list the walk would light.
    #[test]
    fn a_halt_in_the_overflow_guard_names_no_heap_cells() {
        let mut s = Session::compile_at(
            Language::Redextape,
            Options::default(),
            "fn one(n) { [n] } let xs = one(1); let a = 9; let b = 9; cons(a + b, xs)",
            EncodingKind::Binary,
            Some(4),
        )
        .session
        .expect("compiles");
        let (_, last) = last_tm_frames(&mut s);
        let cursor = &char_leg(&s).cursor;
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "the premise: it halted in the guard");
        assert!(!tm_walk(&s, default_key(&s)).is_empty(), "the premise: rr names a list");
        assert_eq!((last.result, s.tm_state(0).expect("TM available").result), (None, None));
    }

    /// **A RESULT THAT HOLDS A FUNCTION LIGHTS NO CELL**: a list of functions reads as `[<fn>]`, which names no cell,
    /// so neither the rxm frame nor the TM's last names a cell of it, and the rxm heap carries only `rr`'s cell,
    /// though the walk reaches the closure's cell and those of the list it captures, and the TM's walk the list's
    /// own cell.
    #[test]
    fn a_list_of_functions_result_carries_no_result_cells() {
        let mut s = Session::compile("let xs = [1, 2]; [|x| xs]", EncodingKind::Binary).session.expect("compiles");
        let fun = Decoded::Value { text: "[<fn>]".into() };
        assert_eq!((s.rxm_value(), s.tm_value()), (Ok(fun.clone()), Ok(fun)), "the premise: both legs read it");
        while s.step_rxm().expect("rxm available") {}
        let rr_only = RxmWindow { locals: 0, args: 0, frames: 0, cells: 0, boxes: 0, result: 64 };
        let rxm_entry = s.default_rxm_entry().expect("default rxm");
        let walked = RxmState::window(&rxm_entry.leg.as_ref().expect("rxm available").cursor, None, rr_only);
        assert!(walked.result.is_some_and(|r| r.len == 5), "the premise: the walk reaches five cells");
        let st = s.rxm_state(rr_only).expect("rxm available");
        assert_eq!((st.result, st.cells.len()), (None, 1), "rr's cell alone");
        let owner = rxm_entry.rxm_map.rxm_owner(st.pc);
        assert!(owner.is_some(), "the premise: the halt has an owner");
        assert_eq!(st.source_node, owner, "the frame without the result's cells names its owner still");

        let last = last_tm_frames(&mut s).1;
        assert!(!tm_walk(&s, default_key(&s)).is_empty(), "the premise: the TM's walk finds the list's cell");
        assert_eq!(last.result, None);
    }

    /// **A FUNCTION RESULT MARKS ITS WORD AND LIGHTS NO CELL**: `rr` holds the closure, and the rxm walk from it
    /// reaches the closure's own cell and, for one that captured a list, its environment's and the list's. The
    /// value reads `<fn>`, which a view marks on `rr`, and no cell is carried beside it.
    #[test]
    fn a_function_result_lights_no_rxm_cell() {
        for (src, walk) in [("|x| x + 1", 1), ("let k = [1, 2]; |x| k", 4)] {
            let mut s = Session::compile(src, EncodingKind::Binary).session.expect("compiles");
            assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "<fn>".into() }), "{src}: the word marks");
            while s.step_rxm().expect("rxm available") {}
            let rr_only = RxmWindow { locals: 0, args: 0, frames: 0, cells: 0, boxes: 0, result: 64 };
            let walked = RxmState::window(
                &s.default_rxm_entry().expect("default rxm").leg.as_ref().expect("rxm available").cursor,
                None,
                rr_only,
            );
            assert_eq!(walked.result.map(|r| r.len), Some(walk), "{src}: the premise, the walk reaches the closure");
            let st = s.rxm_state(rr_only).expect("rxm available");
            assert_eq!((st.result, st.cells.len()), (None, 1), "{src}: rr's cell alone");
        }
    }

    /// The TM's walk follows a list's spine, and a list of functions' spine is the cells the walk reaches: the
    /// value reads `[<fn>, <fn>]`, which a view marks on field 0 of REG, and the last frame lights no cell of it.
    /// A bare function reaches no HEAP cell on the TM, so a list is the case that can tell.
    #[test]
    fn a_list_of_functions_lights_no_tm_cell() {
        for &kind in MachineKind::ALL {
            let mut s = Session::compile("[|x| x, |y| y + 1]", kind).session.expect("compiles");
            assert_eq!(s.tm_value(), Ok(Decoded::Value { text: "[<fn>, <fn>]".into() }), "{kind:?}: the word marks");
            let last = last_tm_frames(&mut s).1;
            assert!(!tm_walk(&s, default_key(&s)).is_empty(), "{kind:?}: the premise, the TM's walk finds the spine");
            assert_eq!((last.result, s.tm_state(0).expect("TM available").result), (None, None), "{kind:?}");
        }
    }

    /// `[0, 0]` paired with itself 22 times, each pair holding the one before twice: 46 cells, and past
    /// `MAX_PRINT_NODES` printed.
    fn shared_pairs() -> String {
        let pairs: String = (1..=22).map(|k| format!("let a{k} = [a{}, a{}]; ", k - 1, k - 1)).collect();
        format!("let a0 = [0, 0]; {pairs}a22")
    }

    /// **A RESULT NO VIEW CAN MARK CARRIES NO CELLS, THOUGH ITS TYPE DECODES**: the rxm and TM legs decode
    /// `shared_pairs`'s list and refuse to print it, so neither the rxm frame nor the TM's last names a cell of it,
    /// and the rxm heap carries only `rr`'s cell, though both walks reach the list's cells.
    #[test]
    fn a_result_too_large_to_print_carries_no_result_cells() {
        let mut s = Session::compile(&shared_pairs(), EncodingKind::Binary).session.expect("compiles");
        assert_eq!(s.rxm_value(), Ok(Decoded::TooLargeToPrint), "the premise: rxm decodes it and refuses the print");
        while s.step_rxm().expect("rxm available") {}
        let rr_only = RxmWindow { locals: 0, args: 0, frames: 0, cells: 0, boxes: 0, result: 64 };
        let rxm_entry = s.default_rxm_entry().expect("default rxm");
        let walked = RxmState::window(&rxm_entry.leg.as_ref().expect("rxm available").cursor, None, rr_only);
        assert!(walked.result.is_some_and(|r| r.len == 46), "the premise: the walk reaches 46 cells");
        let st = s.rxm_state(rr_only).expect("rxm available");
        assert_eq!((st.result, st.cells.len()), (None, 1), "rr's cell alone");
        let owner = rxm_entry.rxm_map.rxm_owner(st.pc);
        assert!(owner.is_some(), "the premise: the halt has an owner");
        assert_eq!(st.source_node, owner, "the frame without the result's cells names its owner still");

        for kind in [MachineKind::Binary, MachineKind::Symbolic] {
            let mut s = Session::compile(&shared_pairs(), kind).session.expect("compiles");
            let last = last_tm_frames(&mut s).1;
            assert_eq!(
                s.tm_value(),
                Ok(Decoded::TooLargeToPrint),
                "{kind:?}: the premise, it decodes and is not printed"
            );
            assert!(!tm_walk(&s, default_key(&s)).is_empty(), "{kind:?}: the premise, the walk finds the list's cells");
            assert_eq!(last.result, None, "{kind:?}");
        }
    }

    /// The mirror of the λ case: every TM method answers `Err` when the leg is absent rather than
    /// panicking. `TooDeep` reaches the TM lowering too, so a deep-enough list literal declines both.
    #[test]
    fn a_declined_tm_leg_reports_why_and_refuses_its_methods() {
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let c = Session::compile(&src, EncodingKind::Unary);
        assert!(c.diagnostics.is_empty(), "this program is well-formed; only the backends refuse it");
        let mut s = c.session.expect("a session with two declined legs is still a session");

        let st = s.tm_status();
        assert!(!st.available, "a Core this deep is refused by the TM lowering");
        assert!(!st.reason.is_empty(), "the reason is the payload the UI needs");
        assert_eq!(st.width, None);
        assert_eq!(s.tm_program(), Err(SessionError::TmAbsent));
        assert_eq!(s.tm_state(1), Err(SessionError::TmAbsent));
        assert_eq!(s.tape_slice(0, 0, 4), Err(SessionError::TmAbsent));
        assert_eq!(s.step_tm(), Err(SessionError::TmAbsent));
        assert_eq!(s.raise_tm_cap(1, 1), Err(SessionError::TmAbsent));
        assert_eq!(s.rewind_tm(), Err(SessionError::TmAbsent));

        // 2048 is above BOTH lowering guards, so this is also the case where every method on the
        // session refuses — the shape the UI must render honestly rather than as an error.
        assert!(!s.lambda_status().available, "2048 is above the λ lowering guard too");
        assert_eq!(s.step_lambda(), Err(SessionError::LambdaAbsent));
        assert_eq!(s.raise_lambda_cap(1), Err(SessionError::LambdaAbsent));
        assert_eq!(s.forget_lambda_before(1), Err(SessionError::LambdaAbsent));
    }

    /// The countdown example compiles through the rxC front-end and prints as C writes a list. An rxC
    /// refusal leaves no session, and `analyze` agrees with `compile` about it as it does for redextape below.
    #[test]
    fn an_rxc_program_compiles_through_its_own_front_end() {
        let countdown = include_str!("../../../web/src/examples/countdown.rxc");
        for width in [None, Some(16)] {
            let c = Session::compile_at(Language::C, Options::default(), countdown, EncodingKind::Binary, width);
            assert_eq!(c.diagnostics, Vec::new(), "width {width:?}");
            let s = c.session.expect("a session");
            assert_eq!(s.evaluate(), Decoded::Value { text: "{4, 3, 2, 1}".to_string() }, "width {width:?}");
        }
        let refused = Session::compile_at(Language::C, Options::default(), "1 + 2", EncodingKind::Binary, None);
        assert!(refused.session.is_none(), "no tree, so no session");
        assert_eq!(
            refused.diagnostics.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(),
            vec!["expected a function, found `1`", "the program has no `main` function"]
        );
        assert_eq!(analyze(Language::C, Options::default(), "1 + 2"), refused.diagnostics);
        assert!(
            Session::compile_at(Language::Redextape, Options::default(), "1 + 2", EncodingKind::Binary, None)
                .session
                .is_some()
        );
    }

    /// An rxC struct reads with C's designators on all four legs, since each prints by the program's
    /// language as well as its type.
    #[test]
    fn an_rxc_struct_reads_with_designators_on_four_legs() {
        let src = "struct point { nat x; nat y; }; \
                   struct point mk(nat n) { return (struct point){.y = n + 1, .x = n}; } \
                   struct point main() { struct point p = mk(3); p.y *= 2; return p; }";
        let c = Session::compile_at(Language::C, Options::default(), src, EncodingKind::Binary, None);
        assert_eq!(c.diagnostics, Vec::new());
        let mut s = c.session.expect("a session");
        let want = Decoded::Value { text: "{.x = 3, .y = 8}".to_string() };
        assert_eq!(s.evaluate(), want, "the reference's print");
        assert_eq!(s.run_lambda(10_000_000).expect("λ leg present"), RunStatus::Ended);
        assert_eq!(s.lambda_value(), Ok(want.clone()), "λ");
        assert_eq!(s.rxm_value(), Ok(want.clone()), "rxm");
        assert_eq!(s.tm_value(), Ok(want), "TM");
    }

    /// `analyze` is the CHEAP diagnostics path, and its separation from `compile` is the whole point:
    /// linting through `compile` would lower the program three ways, run its rxm to the end and simulate
    /// a Turing machine to a halt on every keystroke.
    #[test]
    fn analyze_reports_diagnostics_without_building_a_session() {
        let clean = analyze(Language::Redextape, Options::default(), "let x = 40; x + 2");
        assert!(clean.is_empty(), "a clean program has no diagnostics, got {clean:?}");

        let broken = analyze(Language::Redextape, Options::default(), "let x = ;");
        assert!(!broken.is_empty(), "a parse error must be reported");
        assert!(broken.iter().any(|d| d.severity == Severity::Error));

        assert_eq!(
            broken,
            Session::compile("let x = ;", EncodingKind::Unary).diagnostics,
            "analyze and compile must not disagree about what is wrong with a program"
        );

        // A parse error is the one place lints structurally cannot run on EITHER path, so the assertion
        // above cannot tell "compile also runs lints" apart from "compile has no error diagnostics to
        // compare against". A warning-only program closes that gap: `x` is declared `mut` and never
        // assigned, which is exactly `lints::check`'s does-not-need-`mut` rule and nothing else.
        let warned = analyze(Language::Redextape, Options::default(), "let mut x = 1; x + 1");
        assert!(!warned.is_empty(), "an unnecessary `mut` must be reported");
        assert!(warned.iter().all(|d| d.severity == Severity::Warning), "this program has no error, only a lint");

        let compiled = Session::compile("let mut x = 1; x + 1", EncodingKind::Unary);
        assert_eq!(warned, compiled.diagnostics, "analyze and compile must not disagree about a warning either");
        assert!(compiled.session.is_some(), "a warning must not block a session from being built");
    }

    /// Church 42 decodes to 42, but only after the run reaches its end.
    #[test]
    fn lambda_value_decodes_the_normal_form() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.lambda_value(), Ok(Decoded::Unfinished), "nothing to decode before the run ends");
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Ended);
        assert_eq!(s.lambda_value(), Ok(Decoded::Value { text: "42".to_string() }));
    }

    /// The λ answer must equal the reference answer. This is the three-way oracle's λ half, asserted at
    /// the layer the product reads rather than at core's.
    #[test]
    fn the_lambda_leg_agrees_with_the_reference() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "1 + 2 * 3"] {
            let c = Session::compile(src, EncodingKind::Unary);
            let mut s = c.session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::Ended, "{src}");
            assert_eq!(s.lambda_value(), Ok(s.evaluate()), "{src}: the λ leg and the reference disagree");
        }
    }

    /// A capped run is `Unfinished`, not `Undecodable` — it has a term, it is simply not a normal form.
    #[test]
    fn a_capped_lambda_run_is_unfinished() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        s.cap_lambda_at(3);
        assert_eq!(s.run_lambda(1_000_000).expect("present"), RunStatus::Capped);
        assert_eq!(s.lambda_value(), Ok(Decoded::Unfinished));
    }

    /// An absent λ leg is an error, not a `Decoded` variant — "this program has no λ backend" is a fact
    /// about the program, and flattening it into "no value" loses the reason.
    #[test]
    fn lambda_value_on_an_absent_leg_is_an_error() {
        let c = Session::compile(LAMBDA_DECLINES, EncodingKind::Unary);
        let s = c.session.expect("the TM leg handles this program");
        assert_eq!(s.lambda_value(), Err(SessionError::LambdaAbsent));
    }

    /// The TM's answer comes from the run `compile` ALREADY performed. Driving the cursor for the same
    /// answer would simulate the machine a second time.
    #[test]
    fn tm_value_decodes_the_run_compile_already_performed() {
        let c = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary);
        let s = c.session.expect("compiles");
        // No stepping: the cursor is still at 0 and the value is already known.
        assert_eq!(s.tm_state(1).expect("present").step, 0);
        assert_eq!(s.tm_value(), Ok(Decoded::Value { text: "42".to_string() }));
    }

    /// All three legs must agree. This is the three-way oracle asserted at the layer the product reads.
    #[test]
    fn all_three_legs_agree() {
        for src in ["let x: Nat = 40; x + 2", "[1, 2, 3]", "true", "1 + 2 * 3"] {
            let c = Session::compile(src, EncodingKind::Unary);
            let mut s = c.session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::Ended, "{src}");
            let reference = s.evaluate();
            assert_eq!(s.lambda_value(), Ok(reference.clone()), "{src}: λ disagrees with the reference");
            assert_eq!(s.tm_value(), Ok(reference), "{src}: TM disagrees with the reference");
        }
    }

    /// `total_steps` describes the WHOLE run; `run` describes where the CURSOR is. A renderer showing
    /// "step 40 of 2,870" reads both, and they are different numbers about different things.
    #[test]
    fn tm_status_reports_the_whole_runs_length_alongside_the_cursors_position() {
        let c = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary);
        let mut s = c.session.expect("compiles");
        assert_eq!(s.tm_status().total_steps, Some(2870), "the length of the whole run");
        assert_eq!(s.tm_status().run, Some(RunStatus::Running), "the cursor has not moved");

        let mut driven = 0;
        while s.step_tm().expect("present") {
            driven += 1;
        }
        assert_eq!(driven, 2870, "the cursor reaches the length the fitting run reported");
        assert_eq!(s.tm_status().total_steps, Some(2870), "unchanged: it was never about the cursor");
    }

    /// A declined TM leg has no run, so no length.
    ///
    /// BOTH SHAPES OF DECLINE, because they reach the field by different routes and only one of them is
    /// obvious. A `Lower` decline is the lowering's `Err`, before any run, so `total_steps` is genuinely
    /// `None`; an `Overflow` decline arrives inside an `Ok` carrying the real δ-count of the attempt
    /// that overflowed, and `tm_status` withholds it anyway. A status offering a length beside
    /// `available: false` would be describing a run the caller has no cursor to reach.
    #[test]
    fn a_declined_tm_leg_reports_no_total_steps() {
        let s = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert!(s.tm_status().total_steps.is_some(), "an available leg has a length");

        // `TooDeep` out of the TM lowering: the program never ran a step, so there is no count at all.
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        assert!(!s.tm_status().available, "2048 elements must still be above the TM lowering guard");
        assert_eq!(
            s.default_tm_entry().expect("default tm").total_steps,
            None,
            "a program that never ran has no δ-count"
        );
        assert_eq!(s.tm_status().total_steps, None);

        // `Overflow`: the attempts DID run, and the field holds the last one's count.
        let s = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary)
            .session
            .expect("a declined leg is still a session");
        assert!(!s.tm_status().available, "no width up to the ceiling fits an unbounded counter");
        assert!(
            s.default_tm_entry().expect("default tm").total_steps.is_some(),
            "the overflowing attempt ran, and its count is real"
        );
        assert_eq!(s.tm_status().total_steps, None, "but a declined leg still reports no length");
    }

    /// **`tmValue()` AND `tmStatus().run` MUST NOT CONTRADICT EACH OTHER**, and a raised cap is the
    /// one place they could. `RunStatus::Capped` exists specifically so a renderer can offer
    /// "continue"; taking that offer would produce a UI showing a halted machine with no answer,
    /// permanently, if `CharLeg::run_end` alone were read: `CharLeg::new` writes it once, and a capped
    /// compile's is `NoHalt`.
    ///
    /// THE SEQUENCE IS DRIVEN, NOT CONSTRUCTED. Every step here is one a renderer takes: step until the
    /// cursor stops, read `run` to learn the run may continue, raise, step again, read the answer.
    ///
    /// `[1, 2, 3]` auto-fits to `MIN_FIELD_WIDTH`, so the machine this budget stops early is the same
    /// machine an unbudgeted run would have built — the tapes it halts on decode at the width
    /// `tm_value` decodes at, rather than at some wider one the fitting loop never got to try.
    #[test]
    fn a_raised_tm_cap_driven_to_a_halt_answers_what_the_status_claims() {
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps(
            Language::Redextape,
            Options::default(),
            "let xs: List<Nat> = [1, 2, 3]; xs",
            EncodingKind::Unary,
            None,
            caps,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("a capped run yields a working session, which is the point of the HitCap arm");
        assert!(
            matches!(char_leg(&s).run_end, RunEnd::NoHalt),
            "a capped compile reached no final configuration to record"
        );

        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Capped), "a spent budget is Capped, not Ended");
        assert_eq!(s.tm_value(), Ok(Decoded::Unfinished), "and there is genuinely nothing to decode yet");

        // Taking the "continue" offer that `Capped` exists to make honest.
        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        let last = last_tm_frames(&mut s).1;

        assert_eq!(s.tm_status().run, Some(RunStatus::Ended), "the raised cap carried the cursor to a halt");
        assert_eq!(
            s.tm_value(),
            Ok(Decoded::Value { text: "[1, 2, 3]".to_string() }),
            "the status says this machine halted, so the value must be the halted machine's"
        );
        // THE ACCEPT STATE'S FRAME, the last a recording takes, where `tm_value` still answers `Unfinished` for a run
        // the cap stopped: it names the list's HEAP cells all the same, as an uncapped run's last frame does.
        let mut uncapped =
            Session::compile("let xs: List<Nat> = [1, 2, 3]; xs", EncodingKind::Unary).session.expect("compiles");
        let runs =
            last_tm_frames(&mut uncapped).1.result.expect("the uncapped run's last frame names the list's cells");
        assert_eq!(last.result, Some(runs), "the continued run's last recorded frame names the same HEAP cells");
    }

    /// `src` compiled under a ten-step TM cap, stepped to that cap, then continued to its halt, which must be in
    /// the overflow guard at width 4: the capped attempt at 4 stopped before anything outgrew its field, so
    /// auto-fit kept 4, and the continued cursor's tapes hold fields cut to four bits.
    fn continued_into_overflow(src: &str) -> Session {
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps(
            Language::Redextape,
            Options::default(),
            src,
            EncodingKind::Binary,
            None,
            caps,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("a capped run yields a working session");
        assert_eq!(s.tm_status().width, Some(4), "the capped attempt at 4 overflowed nothing, so auto-fit kept 4");

        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Capped), "the premise: the budget ran out first");
        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        let cursor = &char_leg(&s).cursor;
        let halted = &cursor.machine().states[cursor.state() as usize];
        assert!(
            halted.name == tm::build::OVERFLOW_STATE && !halted.accept,
            "the premise: the continued run halted in the overflow guard, not in `{}`",
            halted.name
        );
        s
    }

    /// The words a TM leg fitted to four cells answers once its continued run halts in the guard.
    const FITTED_4_OVERFLOW: &str = "a number the machine stores (a value, an address or a call's return tag) outgrew \
                                     the 4-cell tape field this run was fitted to; it needs a field wider than 4 cells";

    /// `9 + 9` needs five bits, and ten steps at four reach no overflow. The continued machine's cut fields
    /// decode without complaint to a wrong number, so the answer is a fault that names the width and asks for a
    /// wider one, never a value.
    #[test]
    fn a_raised_tm_cap_driven_into_overflow_reports_no_value() {
        let s = continued_into_overflow("let a: Nat = 9; let b: Nat = 9; a + b");
        assert_eq!(s.tm_value(), Ok(Decoded::Fault { message: FITTED_4_OVERFLOW.to_string() }));
    }

    /// A call's return tag reaches the same guard with every value fitting: of seventeen call sites, the one the
    /// `else` branch takes is ordinal 16, which needs five bits, while the values it computes are 1, 0 and 3. So
    /// the words cannot say only that a value outgrew the field.
    #[test]
    fn a_return_tag_continued_into_overflow_is_named_in_the_fault() {
        let s = continued_into_overflow(&many_call_sites());
        assert_eq!(s.tm_value(), Ok(Decoded::Fault { message: FITTED_4_OVERFLOW.to_string() }));
    }

    /// At the widest width there is no wider one to point at, whether the width was fitted or pinned, and the words
    /// do not promise that the program is fine.
    #[test]
    fn an_overflow_at_the_widest_width_points_at_no_wider_one() {
        for (from, field) in [(FieldFrom::Fit, "this run was fitted to"), (FieldFrom::Pinned, "chosen for this run")] {
            assert_eq!(
                overflowed_at(tm::MAX_FIELD_WIDTH, from),
                Decoded::Fault {
                    message: format!(
                        "a number the machine stores (a value, an address or a call's return tag) outgrew the \
                         64-cell tape field {field}, the widest there is; the program may be fine"
                    )
                },
                "{from:?}"
            );
        }
    }

    /// The fault a pinned width's overflow answers: it names the width the caller chose and the width select's
    /// other choices, as something to try, since no width may fit (unary `fact(12)` overflows at every one).
    fn pinned_overflow_at_4() -> Result<Decoded, SessionError> {
        Ok(Decoded::Fault {
            message: "a number the machine stores (a value, an address or a call's return tag) outgrew the 4-cell \
                      tape field chosen for this run; try a wider width, or auto"
                .to_string(),
        })
    }

    /// `1 + 2` fits the narrowest width under binary, so a pinned 16 can only come from the pin.
    #[test]
    fn a_pinned_width_builds_the_machine_at_that_width() {
        let auto = Session::compile("1 + 2", EncodingKind::Binary).session.expect("compiles");
        assert_eq!(auto.tm_status().width, Some(tm::MIN_FIELD_WIDTH), "the premise: auto fits the narrowest");

        let s = Session::compile_at(Language::Redextape, Options::default(), "1 + 2", EncodingKind::Binary, Some(16))
            .session
            .expect("compiles");
        assert_eq!(s.tm_status().width, Some(16));
        assert_eq!(s.tm_program().expect("TM available").width, Some(16));
        assert_eq!(s.tm_value(), Ok(Decoded::Value { text: "3".to_string() }));
    }

    /// Pinned at the width auto fitted, a session is auto's: the same status, machine and value. Each fixture
    /// fits wider than the narrowest width, so a pin that fell back to the first rung of the search would show.
    #[test]
    fn pinning_the_width_auto_fitted_changes_nothing() {
        for (src, kind) in [
            ("let x: Nat = 40; x + 2", EncodingKind::Binary),
            ("let x: Nat = 40; x + 2", EncodingKind::Unary),
            ("[5, 6, 7]", EncodingKind::Unary),
        ] {
            let auto = Session::compile(src, kind).session.expect("compiles");
            let width = auto.tm_status().width.expect("the TM leg runs this");
            assert!(width > tm::MIN_FIELD_WIDTH, "{src} {kind:?}: fits at the narrowest width");

            let pinned = Session::compile_at(Language::Redextape, Options::default(), src, kind, Some(width))
                .session
                .expect("compiles");
            assert_eq!(pinned.tm_status(), auto.tm_status(), "{src} {kind:?}");
            assert_eq!(pinned.tm_program(), auto.tm_program(), "{src} {kind:?}");
            assert_eq!(pinned.tm_value(), auto.tm_value(), "{src} {kind:?}");
        }
    }

    /// **A PINNED WIDTH THAT A VALUE OUTGROWS KEEPS ITS TM**, where auto would widen: `9 + 9` needs five bits. The
    /// leg can be stepped to its halt in the guard, and its length is the run `compile` performed.
    ///
    /// **THE VALUE IS THE FAULT FROM THE MOMENT `compile` RETURNS**, as a finished run's value is, not `Unfinished`
    /// until the cursor gets there: a renderer reads `Unfinished` as a run stopped at a cap. A rewound cursor has
    /// not halted, and the answer is still the run's.
    #[test]
    fn a_pinned_width_that_overflows_keeps_its_tm_and_answers_a_fault() {
        let mut s = Session::compile_at(
            Language::Redextape,
            Options::default(),
            "let a = 9; let b = 9; a + b",
            EncodingKind::Binary,
            Some(4),
        )
        .session
        .expect("compiles");
        let st = s.tm_status();
        assert!(st.available, "a pinned overflow keeps its leg, but: {}", st.reason);
        assert_eq!(st.width, Some(4));
        let n = st.total_steps.expect("the run compile performed has a length");
        assert!(n > 0);
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "before a single step");

        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        let cursor = &char_leg(&s).cursor;
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "the premise: it halted in the guard");
        assert_eq!(s.tm_state(0).expect("TM available").step, n, "the cursor's halt is the run compile performed");
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "at the halt");

        s.rewind_tm().expect("TM available");
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "rewound");
    }

    /// What outgrows a pinned width can be a call's return tag while every value fits, and the fault names it: of
    /// seventeen call sites, the `else` branch takes ordinal 16, which needs five bits, while the values it
    /// computes are 1, 0 and 3. One bit wider, the same program answers its value.
    #[test]
    fn a_return_tag_that_outgrows_a_pinned_width_is_named_in_its_fault() {
        let src = many_call_sites();
        let at = |w| {
            Session::compile_at(Language::Redextape, Options::default(), &src, EncodingKind::Binary, Some(w))
                .session
                .expect("compiles")
        };
        let wider = at(5).tm_value();
        assert_eq!(wider, Ok(Decoded::Value { text: "3".to_string() }), "the premise: five bits hold every number");
        assert_eq!(at(4).tm_value(), pinned_overflow_at_4());
    }

    /// Seventeen call sites whose values all fit four bits: sixteen in the `then` branch, then the one the `else`
    /// branch takes, whose return tag is ordinal 16 and needs five bits.
    fn many_call_sites() -> String {
        let calls = vec!["f(0)"; 16].join(" + ");
        format!("fn f(x) {{ x }} let c = 1; if c == 0 {{ {calls} + 7 }} else {{ f(3) }}")
    }

    /// **PINNED AT 4, THE RETURN TAG'S OVERFLOW KEEPS THE TM**, and the leg steps to its halt in the guard rather
    /// than resuming after the wrong call site; **AUTO WIDENS PAST 4** and answers the `else` branch's `3`. Without
    /// the return-tag guard the tag written at four bits wraps, auto keeps 4, and the machine halts normally with
    /// a wrong value.
    #[test]
    fn a_program_whose_call_tags_outgrow_a_pinned_width_keeps_its_tm_and_halts_in_overflow() {
        let src = many_call_sites();
        let auto = Session::compile(&src, EncodingKind::Binary).session.expect("compiles");
        assert_eq!(auto.tm_value(), Ok(Decoded::Value { text: "3".to_string() }), "auto");
        assert_eq!(auto.tm_status().width, Some(8), "auto-fit overflows at 4 and settles on the next rung");

        let mut s = Session::compile_at(Language::Redextape, Options::default(), &src, EncodingKind::Binary, Some(4))
            .session
            .expect("compiles");
        let st = s.tm_status();
        assert!(st.available, "a pinned overflow keeps its leg, but: {}", st.reason);
        assert_eq!(st.width, Some(4));
        let n = st.total_steps.expect("the run compile performed has a length");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        let cursor = &char_leg(&s).cursor;
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "it halted in the guard");
        assert_eq!(s.tm_state(0).expect("TM available").step, n, "the cursor's halt is the run compile performed");
        assert_eq!(s.tm_value(), pinned_overflow_at_4(), "at the halt");
    }

    /// Auto declines this counter at the widest width (`a_value_that_fits_no_width_declines_the_tm_leg_as_overflow`);
    /// pinned there, the same overflow is kept. An `Int` past 64 bits is the program's own error, and it ends in the
    /// same guard with the same fault, which is why the words cannot say whose limit was met.
    #[test]
    fn a_pinned_widest_width_that_overflows_is_kept() {
        for (src, kind) in [
            ("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary),
            ("9223372036854775807 + 1", EncodingKind::Binary),
        ] {
            let s = Session::compile_at(Language::Redextape, Options::default(), src, kind, Some(tm::MAX_FIELD_WIDTH))
                .session
                .expect("compiles");
            assert!(s.tm_status().available, "{src}: kept, but: {}", s.tm_status().reason);
            assert_eq!(s.tm_value(), Ok(overflowed_at(tm::MAX_FIELD_WIDTH, FieldFrom::Pinned)), "{src}");
        }
    }

    /// The cursor fallback words its fault as the width was asked for. A pinned run capped before its overflow,
    /// then continued into the guard, never had `compile` see the overflow, so only the fallback can answer, and
    /// a fallback that always used auto-fit's words would ask for a wider field rather than a wider width.
    #[test]
    fn a_pinned_run_raised_past_its_cap_into_overflow_answers_the_pinned_fault() {
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps(
            Language::Redextape,
            Options::default(),
            "let a: Nat = 9; let b: Nat = 9; a + b",
            EncodingKind::Binary,
            Some(4),
            caps,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("a capped run yields a working session");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Capped), "the premise: the budget ran out first");
        assert_eq!(s.tm_value(), Ok(Decoded::Unfinished));

        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        let cursor = &char_leg(&s).cursor;
        assert!(tm::is_overflow_guard(cursor.machine(), cursor.state()), "the premise: it halted in the guard");
        assert_eq!(s.tm_value(), pinned_overflow_at_4());
    }

    /// Once a raised cap carries the cursor to a halt, `total_steps` is that run's length, not the count `compile`'s
    /// capped run stopped at: the results row reads it as the length beside the value the cursor's tapes hold, so
    /// it must be the count an uncapped compile reports. Rewound, the cursor no longer holds the end, and both
    /// answers go back to `compile`'s run.
    #[test]
    fn a_tm_run_carried_to_a_halt_by_a_raised_cap_reports_its_own_length() {
        let src = "let a = 2; let b = 3; a + b";
        let compile = |steps| {
            let caps = tm::TmCaps { steps, cells: tm::TM_DEFAULT_CAPS.cells };
            Session::compile_with_caps(
                Language::Redextape,
                Options::default(),
                src,
                EncodingKind::Binary,
                None,
                caps,
                tm::rxm::DEFAULT_CAPS,
            )
            .session
            .expect("compiles")
        };
        let whole = compile(tm::TM_DEFAULT_CAPS.steps).tm_status();
        let mut s = compile(10);
        assert_eq!(s.tm_status().total_steps, Some(10), "the premise: compile's run stopped at the cap");
        assert_eq!(s.tm_status().width, whole.width, "the premise: both runs are of the same machine");

        while s.step_tm().expect("TM available") {}
        s.raise_tm_cap(1_000_000, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        assert_eq!(s.tm_status().run, Some(RunStatus::Ended));
        assert_eq!(s.tm_value(), Ok(Decoded::Value { text: "5".to_string() }));
        assert!(whole.total_steps > Some(10), "the premise: the whole run is longer than the cap");
        assert_eq!(s.tm_status().total_steps, whole.total_steps);

        s.rewind_tm().expect("TM available");
        assert_eq!((s.tm_status().total_steps, s.tm_value()), (Some(10), Ok(Decoded::Unfinished)));
    }

    /// A raised cap that stops the cursor short again: `total_steps` is how far the run has gone, the cursor's count
    /// once it is past `compile`'s, at the new cap or mid-recording. Beside `Unfinished` the row reads "stopped after
    /// N at a cap", and `compile`'s count would name a stop the cursor has gone past. Rewound, it is `compile`'s again.
    #[test]
    fn a_tm_run_a_raised_cap_stops_short_again_reports_how_far_it_has_gone() {
        let src = "let a = 2; let b = 3; a + b";
        let whole = Session::compile(src, EncodingKind::Binary).session.expect("compiles").tm_status();
        let caps = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let mut s = Session::compile_with_caps(
            Language::Redextape,
            Options::default(),
            src,
            EncodingKind::Binary,
            None,
            caps,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("compiles");
        assert!(whole.total_steps > Some(160), "the premise: no raise below reaches the run's end");

        while s.step_tm().expect("TM available") {}
        s.raise_tm_cap(100, 0).expect("TM available");
        while s.step_tm().expect("TM available") {}
        assert_eq!((s.tm_status().run, s.tm_value()), (Some(RunStatus::Capped), Ok(Decoded::Unfinished)));
        assert_eq!(s.tm_status().total_steps, Some(110), "stopped at the raised cap");

        s.raise_tm_cap(100, 0).expect("TM available");
        for _ in 0..50 {
            s.step_tm().expect("TM available");
        }
        assert_eq!(s.tm_status().run, Some(RunStatus::Running), "the premise: stepped short of the new cap");
        assert_eq!(s.tm_status().total_steps, Some(160), "mid-recording");

        s.rewind_tm().expect("TM available");
        assert_eq!(s.tm_status().total_steps, Some(10), "rewound");
    }

    /// An absent TM leg is an error, matching every other TM method.
    ///
    /// THE FIXTURE IS A PROGRAM THIS BACKEND ACTUALLY DECLINES, and the assertion above the one under
    /// test is what keeps that true rather than an early return: a fixture that starts lowering must
    /// FAIL this test, not pass it while proving nothing.
    #[test]
    fn tm_value_on_an_absent_leg_is_an_error() {
        let s = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary)
            .session
            .expect("a declined TM leg is still a session");
        assert!(!s.tm_status().available, "the fixture must decline, or this test asserts nothing");
        assert_eq!(s.tm_value(), Err(SessionError::TmAbsent));
    }

    // --- the symbolic machine -----------------------------------------------------------------

    const SYMBOLIC: &str = "--encoding symbolic";

    /// `src` with the TM leg `line` asks for, its run and its cursor under `caps`, and that leg's key.
    fn with_tm(language: Language, src: &str, line: &str, caps: tm::TmCaps) -> (Session, String) {
        let c = Session::compile_core_with_caps(language, Options::default(), src, caps, tm::rxm::DEFAULT_CAPS);
        let mut s = c.session.unwrap_or_else(|| panic!("{src} compiles: {:?}", c.diagnostics));
        let key = s.ensure_tm(line).unwrap_or_else(|e| panic!("{line:?}: {e}"));
        (s, key)
    }

    /// `with_tm` for a redextape program on the symbolic machine.
    fn symbolic_of(src: &str, caps: tm::TmCaps) -> (Session, String) {
        with_tm(Language::Redextape, src, SYMBOLIC, caps)
    }

    /// The frames from where `key`'s cursor stands to where it stops.
    fn tm_frames(s: &mut Session, key: &str) -> Vec<TmState> {
        frames_to_end(
            s,
            |s| s.tm_state_for(key, 40).expect("TM available"),
            |s| s.step_tm_for(key).expect("TM available"),
        )
    }

    /// Where `key`'s run stands, how long it is said to be, and its answer.
    fn tm_end(s: &Session, key: &str) -> (Option<RunStatus>, Option<u64>, Decoded) {
        let status = s.tm_status_for(key);
        assert_eq!((status.available, status.width), (true, None), "{key}: a leg with no width");
        (status.run, status.total_steps, s.tm_value_for(key).expect("TM available"))
    }

    fn value(text: &str) -> Decoded {
        Decoded::Value { text: text.to_string() }
    }

    #[test]
    fn a_symbolic_leg_steps_to_its_value() {
        let (mut s, key) = symbolic_of("1 + 2", tm::TM_DEFAULT_CAPS);
        assert_eq!(key, "tm:0:symbolic:auto");
        assert_eq!(tm_end(&s, &key), (Some(RunStatus::Running), Some(4), value("3")), "before a step");
        assert_eq!(s.tm_compile_capped_for(&key), Ok(false));

        let program = s.tm_program_for(&key).expect("TM available");
        assert_eq!((program.tapes, program.width), (9, None));
        let frames = tm_frames(&mut s, &key);
        let names: Vec<&str> = frames.iter().map(|f| program.states[f.state as usize].name.as_str()).collect();
        assert_eq!(names, ["pc0", "pc1", "pc2", "pc3", "halt"]);
        assert_eq!(frames.iter().map(|f| f.window[0].as_str()).collect::<Vec<_>>(), ["0", "0", "0", "3", "3"], "rr");
        assert_eq!(tm_end(&s, &key), (Some(RunStatus::Ended), Some(4), value("3")));
    }

    #[test]
    fn a_register_tape_count_makes_a_leg_of_its_own() {
        let (mut s, auto) = symbolic_of("1 + 2", tm::TM_DEFAULT_CAPS);
        let two = s.ensure_tm("--encoding symbolic --reg-tapes 2").expect("a count the machine takes");
        assert_eq!(two, "tm:0:symbolic:2");
        assert_eq!(s.tm_legs.len(), 2);
        // The registers each leg's shared tape holds.
        let shared = |key: &str| {
            let program = s.tm_program_for(key).expect("TM available");
            let tapes = program.symbolic.expect("a symbolic machine's tapes");
            assert_eq!(tapes.len(), program.tapes, "{key}");
            (tapes.len(), tapes.into_iter().map(|t| t.registers).filter(|r| !r.is_empty()).collect::<Vec<_>>())
        };
        assert_eq!(shared(&auto), (9, vec![]));
        assert_eq!(shared(&two), (8, vec![vec!["rr".to_string(), "r1".to_string()]]));
        assert_eq!(s.tm_value_for(&two), Ok(value("3")));
    }

    /// Under a step cap and under a cell cap, which the nine tapes meet before the first step.
    #[test]
    fn a_symbolic_leg_rewinds_and_raises_its_cap() {
        let by_steps = tm::TmCaps { steps: 2, ..tm::TM_DEFAULT_CAPS };
        let by_cells = tm::TmCaps { cells: 8, ..tm::TM_DEFAULT_CAPS };
        for (caps, stopped_at, (extra_steps, extra_cells)) in [(by_steps, 2, (2, 0)), (by_cells, 0, (0, 1))] {
            let (mut s, key) = symbolic_of("1 + 2", caps);
            assert_eq!(s.tm_compile_capped_for(&key), Ok(true), "{caps:?}");
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Running), Some(stopped_at), Decoded::Unfinished), "{caps:?}");
            let fresh = tm_frames(&mut s, &key);
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Capped), Some(stopped_at), Decoded::Unfinished), "{caps:?}");

            s.raise_tm_cap_for(&key, extra_steps, extra_cells).expect("TM available");
            assert_eq!(s.tm_status_for(&key).run, Some(RunStatus::Running), "{caps:?}");
            tm_frames(&mut s, &key);
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Ended), Some(4), value("3")), "{caps:?}");

            // Under the caps it was built with, so it records what it first did.
            s.rewind_tm_for(&key).expect("TM available");
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Running), Some(stopped_at), Decoded::Unfinished), "{caps:?}");
            assert_eq!(tm_frames(&mut s, &key), fresh, "{caps:?}");
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Capped), Some(stopped_at), Decoded::Unfinished), "{caps:?}");
        }
    }

    /// Each program with the list `rr` names when it faults, which is no result: `one`'s, or none.
    const FAULTS_BESIDE_A_LIST: [(&str, bool); 2] = [("", false), ("fn one(n) { [n] } let xs = one(1); ", true)];

    /// **IT NAMES THE RANGE A SIGNED NUMBER LEFT, NOT A WIDTH**, from the moment the leg is there, and the run can be
    /// stepped to it. The same words answer for a run its cap stopped before the sum, once a raise carries it there.
    #[test]
    fn a_signed_overflow_names_the_range_and_no_width() {
        let fault = Decoded::Fault { message: "integer overflow: a signed number left the 64-bit range".into() };
        let sum = "9223372036854775807 + 1";
        for (before, lists) in FAULTS_BESIDE_A_LIST {
            let src = if lists { format!("{before}cons({sum}, xs)") } else { sum.to_string() };
            let (mut s, key) = symbolic_of(&src, tm::TM_DEFAULT_CAPS);
            let steps = s.tm_status_for(&key).total_steps;
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Running), steps, fault.clone()), "{src}: before a step");
            assert_eq!(s.tm_compile_capped_for(&key), Ok(false), "{src}");

            let frames = tm_frames(&mut s, &key);
            let last = frames.last().expect("a frame");
            assert_eq!(s.tm_program_for(&key).expect("TM available").states[last.state as usize].name, "overflow");
            assert_eq!(Some(last.step), steps, "{src}");
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Ended), steps, fault.clone()), "{src}");
            assert_eq!(!tm_walk(&s, &key).is_empty(), lists, "{src}: the premise, what rr names");
            assert!(frames.iter().all(|f| f.result.is_none()), "{src}");
        }

        let (mut s, key) = symbolic_of(sum, tm::TmCaps { steps: 1, ..tm::TM_DEFAULT_CAPS });
        tm_frames(&mut s, &key);
        assert_eq!(tm_end(&s, &key), (Some(RunStatus::Capped), Some(1), Decoded::Unfinished));
        s.raise_tm_cap_for(&key, 100, 0).expect("TM available");
        tm_frames(&mut s, &key);
        assert_eq!(tm_end(&s, &key), (Some(RunStatus::Ended), Some(3), fault));
    }

    /// The machine spins on the fault, so a raised cap only takes it further.
    #[test]
    fn a_division_by_zero_stops_at_the_cap_and_marks_nothing() {
        for (before, lists) in FAULTS_BESIDE_A_LIST {
            let src = if lists { format!("{before}cons(1 / 0, xs)") } else { "1 / 0".to_string() };
            let (mut s, key) = symbolic_of(&src, tm::TmCaps { steps: 100, ..tm::TM_DEFAULT_CAPS });
            let mut frames = tm_frames(&mut s, &key);
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Capped), Some(100), Decoded::Unfinished), "{src}");
            s.raise_tm_cap_for(&key, 50, 0).expect("TM available");
            frames.extend(tm_frames(&mut s, &key));
            assert_eq!(tm_end(&s, &key), (Some(RunStatus::Capped), Some(150), Decoded::Unfinished), "{src}");
            assert_eq!(!tm_walk(&s, &key).is_empty(), lists, "{src}: the premise, what rr names");
            assert!(frames.iter().all(|f| f.result.is_none()), "{src}");
        }
    }

    #[test]
    fn a_symbolic_run_gives_every_examples_value() {
        let examples = crate::site_examples::site_examples();
        assert!(!examples.is_empty());
        for (name, language, src) in examples {
            let (mut s, key) = with_tm(language, &src, SYMBOLIC, tm::TM_DEFAULT_CAPS);
            let rxm = s.ensure_rxm_for(View::Rxm, "").expect("valid flags");
            let answer = s.tm_value_for(&key);
            assert!(matches!(answer, Ok(Decoded::Value { .. })), "{name}: {answer:?}");
            assert_eq!(answer, s.rxm_value_for(&rxm), "{name}");

            let mut steps = 0;
            while s.step_tm_for(&key).expect("TM available") {
                steps += 1;
            }
            let status = s.tm_status_for(&key);
            assert_eq!((status.run, status.total_steps), (Some(RunStatus::Ended), Some(steps)), "{name}");
        }
    }

    /// The pairs of `[4, -1]`, its last built first. A run its cap stopped short, raised, marks them too: what a frame
    /// names is read off its own tapes, before the leg has an answer.
    #[test]
    fn a_symbolic_list_marks_its_pairs_at_the_halt() {
        for steps in [tm::TM_DEFAULT_CAPS.steps, 3] {
            let (mut s, key) = symbolic_of("[4, -1]", tm::TmCaps { steps, ..tm::TM_DEFAULT_CAPS });
            let mut frames = tm_frames(&mut s, &key);
            if s.tm_status_for(&key).run == Some(RunStatus::Capped) {
                s.raise_tm_cap_for(&key, 1_000, 0).expect("TM available");
                frames.extend(tm_frames(&mut s, &key));
            }
            assert_eq!(s.tm_value_for(&key), Ok(value("[4, -1]")), "{steps}");
            let last = frames.pop().expect("a frame");
            assert!(frames.iter().all(|f| f.result.is_none()), "{steps}: a mark before the halt");
            assert_eq!(last.result, Some(vec![TapeRun { from: 0, to: 4 }]), "{steps}");
            let tapes = s.tm_program_for(&key).expect("TM available").symbolic.expect("a symbolic machine's tapes");
            let heap = tapes.iter().position(|t| t.name == "heap").expect("a heap");
            let cells = s.tape_slice_for(&key, heap, 0, 4).expect("HEAP");
            assert_eq!(cells, ["-1", "0", "4", "1"], "{steps}");
        }
    }

    /// Every state's owner is the one the rxm leg gives its instruction, so the two views and the source light one
    /// another through a leg's own map, whichever passes and frames its flags pick.
    #[test]
    fn a_symbolic_states_owner_is_its_instructions() {
        for level in ["", "-O2"] {
            let (mut s, key) = with_tm(Language::Redextape, FACT, &format!("{SYMBOLIC} {level}"), tm::TM_DEFAULT_CAPS);
            let rxm = s.ensure_rxm_for(View::Rxm, level).expect("valid flags");
            let program = s.tm_program_for(&key).expect("TM available");
            assert_eq!(program.listing, s.rxm_program_for(&rxm).expect("rxm available").listing, "{level:?}");
            let by_instr = s.rxm_owner_for(&rxm);
            let want: Vec<i32> = program.states.iter().map(|st| st.instr.map_or(-1, |i| by_instr[i])).collect();
            assert!(want.iter().any(|&owner| owner >= 0), "{level:?}: the premise, some states have an owner");
            assert_eq!(s.tm_owner_for(&key), want, "{level:?}");
        }
    }

    /// The three ways there is no symbolic machine to run: past the state ceiling, which 1,024 reads of one register
    /// on a shared tape reach, a program that does not lower, and a tape count no line can ask for.
    #[test]
    fn a_symbolic_leg_declines_with_its_reason() {
        let sum = std::iter::successors(Some("a".to_string()), |a| Some(format!("({a} + {a})"))).nth(10);
        let wide = format!("let a = 1; {}", sum.expect("ten doublings"));
        let deep = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let (large, large_key) =
            with_tm(Language::Redextape, &wide, "--encoding symbolic --reg-tapes 1", tm::TM_DEFAULT_CAPS);
        let (unlowered, unlowered_key) = symbolic_of(&deep, tm::TM_DEFAULT_CAPS);
        let (mut uncounted, _) = symbolic_of("1 + 2", tm::TM_DEFAULT_CAPS);
        let uncounted_key = uncounted.ensure_tm_with(OptConfig::default(), TmMachine::Symbolic(RegTapes::Count(0)));
        for (s, key, reason) in [
            (large, large_key, "the machine this program needs is too large to build"),
            (unlowered, unlowered_key, "the program nests deeper than the rxm lowering's"),
            (uncounted, uncounted_key, "the register tape count must be between 1 and 58, not 0"),
        ] {
            let status = s.tm_status_for(&key);
            assert_eq!((status.available, status.total_steps), (false, None), "{key}");
            assert!(status.reason.contains(reason), "{key}: {}", status.reason);
            assert_eq!(s.tm_state_for(&key, 1), Err(SessionError::TmAbsent), "{key}");
            assert!(s.tm_owner_for(&key).is_empty(), "{key}");
        }
    }

    // --- the rxm leg --------------------------------------------------------------------------

    /// The window every rxm test reads through: larger than any program below, so a frame is the whole
    /// machine unless a test says otherwise.
    const RXM_WHOLE: RxmWindow = RxmWindow { locals: 64, args: 16, frames: 8, cells: 16, boxes: 16, result: 64 };

    /// A runaway counter: it never halts, the TM declines it as overflowing every width, and the rxm leg
    /// spends its whole step cap on it at compile time.
    const RUNAWAY: &str = "let mut n = 1; while n > 0 { n = n + 1; } n";

    /// `compile` with `rxm_caps` for the rxm run and the TM's default for the TM run.
    fn compile_rxm_capped(src: &str, rxm_caps: tm::rxm::Caps) -> Session {
        Session::compile_with_caps(
            Language::Redextape,
            Options::default(),
            src,
            EncodingKind::Unary,
            None,
            tm::TM_DEFAULT_CAPS,
            rxm_caps,
        )
        .session
        .expect("compiles")
    }

    /// A program, the caps under which compile's rxm run stops at a stack, heap or memory cap, and that cap:
    /// `fact(3)` under a two-frame stack, `[1, 2, 3]` under a one-cell heap, and `fact(3)` with no memory for
    /// a saved frame.
    fn hard_cap_cases() -> [(&'static str, tm::rxm::Caps, RxmCap); 3] {
        let d = tm::rxm::DEFAULT_CAPS;
        [
            (FACT3, tm::rxm::Caps { stack: 2, ..d }, RxmCap::Stack),
            ("[1, 2, 3]", tm::rxm::Caps { heap: 1, ..d }, RxmCap::Heap),
            (FACT3, tm::rxm::Caps { mem: 0, ..d }, RxmCap::Mem),
        ]
    }

    /// Step the rxm cursor until it stops, and say how many steps it took.
    fn run_rxm_out(s: &mut Session) -> u64 {
        let mut steps = 0;
        while s.step_rxm().expect("rxm available") {
            steps += 1;
        }
        steps
    }

    /// `total_steps` is the whole run's length and `run` is where the cursor stands, as on the TM leg: the
    /// sample's 5 instructions are known before the cursor moves, the cursor reaches exactly that many,
    /// and the total does not move with it. No cap is named beside a running or ended cursor.
    #[test]
    fn the_rxm_status_reports_the_whole_runs_length_alongside_the_cursors_position() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let before = RxmStatus {
            available: true,
            reason: String::new(),
            run: Some(RunStatus::Running),
            cap: None,
            total_steps: Some(5),
        };
        assert_eq!(s.rxm_status(), before, "the whole run's length, and a cursor that has not moved");
        assert_eq!(run_rxm_out(&mut s), 5, "the cursor reaches the length compile's run reported");
        assert_eq!(s.rxm_status(), RxmStatus { run: Some(RunStatus::Ended), ..before }, "a halt is an end");
    }

    /// The rxm leg's answer is known at step 0, from the run `compile` performed, and stays the same once
    /// the cursor has run out — `tm_value`'s arrangement, not `lambda_value`'s.
    #[test]
    fn rxm_value_answers_from_the_run_compile_already_performed() {
        let mut s = Session::compile("let x = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.rxm_state(RXM_WHOLE).expect("rxm available").step, 0, "the cursor has not moved");
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "42".to_string() }));
        run_rxm_out(&mut s);
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "42".to_string() }));
    }

    /// The rxm leg agrees with the reference over the programs `all_three_legs_agree` runs, a list among
    /// them, so the decode reads the heap as well as `rr`.
    #[test]
    fn the_rxm_leg_agrees_with_the_reference() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "1 + 2 * 3"] {
            let s = Session::compile(src, EncodingKind::Unary).session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.rxm_value(), Ok(s.evaluate()), "{src}: rxm disagrees with the reference");
        }
    }

    /// A program the TM declines as overflowing every width still lowers, so it has an rxm leg, and a
    /// program that never halts spends the whole step cap in `compile`: the total is the cap, 5,000,000,
    /// and there is no value. The cursor runs to the same wall, where the status names the step cap, and a
    /// raise lets it go on.
    #[test]
    fn a_runaway_loop_caps_the_rxm_leg_on_steps_where_the_tm_declines() {
        let mut s = Session::compile(RUNAWAY, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(
            s.default_tm_entry().expect("default tm").tm.as_ref().err(),
            Some(&TmDecline::Overflow),
            "the TM declines this program"
        );
        let st = s.rxm_status();
        assert_eq!((st.available, st.run, st.cap), (true, Some(RunStatus::Running), None));
        assert_eq!(st.total_steps, Some(tm::rxm::DEFAULT_CAPS.steps), "compile's run spent the whole step cap");
        assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished), "a capped compile has no value");

        assert_eq!(run_rxm_out(&mut s), tm::rxm::DEFAULT_CAPS.steps, "the cursor stops at the same wall");
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Capped), Some(RxmCap::Steps)));
        s.raise_rxm_cap(1).expect("rxm available");
        assert_eq!(s.step_rxm(), Ok(true), "a step cap is the one a raise resumes");
    }

    /// A program the TM refuses to build — 33 multiplications, one past `MAX_MUL_INSTRS`, the fixture
    /// `sourcemap.rs`'s `the_rxm_half_survives_a_machine_the_tm_refuses` uses — still lowers, and runs.
    #[test]
    fn a_program_the_tm_refuses_to_build_keeps_its_rxm_leg() {
        let src = vec!["1"; 34].join(" * ");
        let s = Session::compile(&src, EncodingKind::Unary).session.expect("compiles");
        assert_eq!(
            s.default_tm_entry().expect("default tm").tm.as_ref().err(),
            Some(&TmDecline::TooLarge),
            "the TM refuses this machine"
        );
        let st = s.rxm_status();
        assert_eq!((st.available, st.total_steps), (true, Some(68)));
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "1".to_string() }));
    }

    /// A program `tm::lower_program` refuses has no rxm leg: the status says why and nothing else, and
    /// every rxm method answers `RxmAbsent`. A 2,048-element list literal nests past the lowering's depth
    /// guard — the fixture `a_declined_tm_leg_reports_why_and_refuses_its_methods` uses — and the link
    /// index has no rxm column for it.
    #[test]
    fn a_program_that_does_not_lower_declines_the_rxm_leg_and_refuses_its_methods() {
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let mut s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        let reason = "the program nests deeper than the rxm lowering's 580 levels".to_string();
        assert_eq!(s.rxm_status(), RxmStatus { available: false, reason, run: None, cap: None, total_steps: None });
        assert_eq!(s.rxm_program(), Err(SessionError::RxmAbsent));
        assert_eq!(s.rxm_state(RXM_WHOLE), Err(SessionError::RxmAbsent));
        assert_eq!(s.step_rxm(), Err(SessionError::RxmAbsent));
        assert_eq!(s.raise_rxm_cap(1), Err(SessionError::RxmAbsent));
        assert_eq!(s.rxm_value(), Err(SessionError::RxmAbsent));
        assert_eq!(s.rewind_rxm(), Err(SessionError::RxmAbsent));
        assert!(s.link_index(65_536).rxm_owner.is_empty(), "no program, no owners");
    }

    /// The CLIF package is handed the program the rxm cursor runs, the program's type and the caps `compile` ran
    /// it under, read off the leg rather than defaulted, and a program that did not lower hands it nothing.
    #[test]
    fn the_clif_input_is_the_program_the_rxm_leg_runs() {
        use redextape_core::ty::Ty;
        let fact_src = include_str!("../../../web/src/examples/fact.rxt");
        let defaults = tm::rxm::DEFAULT_CAPS;
        let fields = |c: tm::rxm::Caps| (c.steps, c.stack, c.heap, c.mem);

        let fact = Session::compile(fact_src, EncodingKind::Unary).session.expect("compiles");
        let leg = fact.default_rxm_entry().expect("default rxm").leg.as_ref().expect("fact lowers");
        let input = fact.clif_input().expect("fact has an rxm leg");
        assert_eq!(input.program, leg.source.program(), "the program the rxm cursor runs");
        assert_eq!(*input.ty, Ty::Int);
        assert_eq!(fields(input.caps), fields(defaults));

        let list = Session::compile("[1, 2, 3]", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(list.clif_input().map(|i| i.ty.clone()), Some(Ty::List(Box::new(Ty::Int))));

        let mut capped = compile_rxm_capped(fact_src, tm::rxm::Caps { steps: 77, ..defaults });
        capped.raise_rxm_cap(1_000).expect("rxm available");
        assert_eq!(capped.clif_input().map(|i| i.caps.steps), Some(77), "compile's caps, not the raised cursor's");

        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let declined = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        assert!(declined.clif_input().is_none(), "no rxm leg, no program to send");
    }

    /// `defunc`'s refusal declines the rxm leg too, in its own words: the nested `g` reads `p`'s `n`, and is
    /// called where a later `let` rebinds `n`, so no value `defunc` could pass it is the one it read. The
    /// reference and λ legs run it; rxm and TM cannot.
    #[test]
    fn a_program_defunc_refuses_declines_the_rxm_leg_with_its_reason() {
        let src = "fn p(n) { fn g(x) { x + n } let n = 100; g(1) } p(5)";
        let s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
        let st = s.rxm_status();
        assert_eq!(
            (st.available, st.reason.as_str()),
            (false, "the rxm backend does not support nested function `g` used where `n` is rebound")
        );
        assert!(s.lambda_status().available, "the λ leg runs it, so the refusal is the rxm lowering's own");
    }

    /// A program the TM lowering refuses declines the TM leg in the lowering's own words, after the prefix, as the
    /// rxm leg's decline names the same construct: `head` alone is a builtin used as a value.
    #[test]
    fn a_program_the_lowering_refuses_declines_the_tm_leg_in_its_words() {
        let s = Session::compile("head", EncodingKind::Unary).session.expect("compiles");
        let st = s.tm_status();
        assert_eq!(
            (st.available, st.reason.as_str()),
            (false, "the program could not be lowered: builtin `head` used as a value")
        );
        assert_eq!(s.rxm_status().reason, "the rxm backend does not support builtin `head` used as a value");
    }

    /// A program too deep for the rxm lowering, which the TM leg lowers through, declines the TM leg in the
    /// lowering's own sentence alone, as it declines the rxm leg: the sentence names the program, so the prefix a
    /// construct the lowering refuses gets would name it twice.
    #[test]
    fn a_program_too_deep_to_lower_declines_the_tm_leg_in_the_lowerings_sentence_alone() {
        let src = format!("[{}]", (0..2048).map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        let s = Session::compile(&src, EncodingKind::Unary).session.expect("a declined leg is still a session");
        let deep = "the program nests deeper than the rxm lowering's 580 levels";
        assert_eq!((s.tm_status().available, s.tm_status().reason.as_str()), (false, deep));
        assert_eq!(s.rxm_status().reason, deep, "the rxm leg's decline, the same sentence");
    }

    /// A stack, heap or memory cap ends the run as a cap that NAMES ITSELF, and no raise resumes it, in each of
    /// `hard_cap_cases`. The cursor stops where `compile`'s run did, and the value stays `Unfinished` because
    /// there is no end anywhere.
    #[test]
    fn a_hard_cap_names_itself_and_does_not_resume() {
        for (src, caps, cap) in hard_cap_cases() {
            let mut s = compile_rxm_capped(src, caps);
            let total = s.rxm_status().total_steps;
            assert_eq!(Some(run_rxm_out(&mut s)), total, "{cap:?}: the cursor stops where compile's run did");
            let capped = (Some(RunStatus::Capped), Some(cap));
            assert_eq!((s.rxm_status().run, s.rxm_status().cap), capped, "{cap:?}");
            s.raise_rxm_cap(1_000_000).expect("rxm available");
            assert_eq!(s.step_rxm(), Ok(false), "{cap:?}: more steps cannot resume it");
            assert_eq!((s.rxm_status().run, s.rxm_status().cap), capped, "{cap:?}");
            assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished), "{cap:?}");
        }
    }

    /// A compile the step cap stopped has no value; the cursor reaches the same cap, a raise carries it to
    /// the halt, and the value is then decoded from the CURSOR — including the heap, which `[1, 2, 3]`
    /// needs and `compile`'s capped run never kept.
    #[test]
    fn a_raised_step_cap_carries_the_rxm_cursor_to_a_value() {
        let mut s = compile_rxm_capped("[1, 2, 3]", tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS });
        assert_eq!(s.rxm_status().total_steps, Some(3), "a capped run's total is where the cap fired");
        assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished));
        assert_eq!(run_rxm_out(&mut s), 3);
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Capped), Some(RxmCap::Steps)));

        s.raise_rxm_cap(1_000_000).expect("rxm available");
        run_rxm_out(&mut s);
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Ended), None));
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "[1, 2, 3]".to_string() }));
    }

    /// A fault is an end and the leg's value: `head([])` types, and its `head` meets
    /// `nil` at instruction 1. From `compile`'s run the value is there at step 0; the cursor ends
    /// on the same fault; and a compile the step cap stopped short of it reaches it through a raise, with
    /// the fault then read off the cursor.
    #[test]
    fn a_fault_ends_the_rxm_run_and_is_its_value() {
        let fault = Decoded::Fault { message: "head of empty list at pc1".to_string() };
        let mut s = Session::compile("head([])", EncodingKind::Unary).session.expect("compiles");
        assert_eq!(s.rxm_value(), Ok(fault.clone()), "compile's run faulted");
        run_rxm_out(&mut s);
        assert_eq!((s.rxm_status().run, s.rxm_status().cap), (Some(RunStatus::Ended), None), "a fault is an end");
        assert_eq!(s.rxm_value(), Ok(fault.clone()));

        let mut s = compile_rxm_capped("head([])", tm::rxm::Caps { steps: 1, ..tm::rxm::DEFAULT_CAPS });
        assert_eq!(s.rxm_value(), Ok(Decoded::Unfinished), "the cap stopped compile's run before the fault");
        run_rxm_out(&mut s);
        s.raise_rxm_cap(1_000_000).expect("rxm available");
        run_rxm_out(&mut s);
        assert_eq!(s.rxm_value(), Ok(fault), "the cursor's own fault, in the same words");
    }

    /// An rxm fault is a step of its own, as the asm leg counts one: `head([])`'s `nil` completes and its `head`
    /// faults, so the cursor counts one instruction and the leg two. `step_rxm` answers `true` once for the fault,
    /// whose frame is one step past the `nil`'s with nothing next and nothing written, and the run's length counts
    /// it, from `compile`'s run, after a rewind, and after a raise carries the cursor to it.
    #[test]
    fn an_rxm_fault_is_a_step_of_its_own() {
        let frame = |s: &Session| {
            let st = s.rxm_state(RXM_WHOLE).expect("rxm available");
            (st.step, st.pc, st.next, st.wrote)
        };
        let mut s = Session::compile("head([])", EncodingKind::Unary).session.expect("compiles");
        assert!(s.step_rxm().expect("rxm available"));
        assert_eq!(frame(&s), (1, 1, Some(1), Some("r0".to_string())), "the `nil`, with the `head` next");
        assert!(s.step_rxm().expect("rxm available"), "the fault is a step");
        assert_eq!(frame(&s), (2, 1, None, None), "the fault's own frame");
        assert!(!s.step_rxm().expect("rxm available"), "and the run's last");
        let cursor = &s.default_rxm_entry().expect("default rxm").leg.as_ref().expect("rxm available").cursor;
        assert_eq!(cursor.steps_taken(), 1, "the premise: the cursor completed one instruction");
        assert_eq!(s.rxm_status().total_steps, Some(2), "compile's run counts the fault");

        s.rewind_rxm().expect("rxm available");
        assert_eq!(frame(&s), (0, 0, Some(0), None), "rewound before the fault");
        assert_eq!(run_rxm_out(&mut s), 2, "and the fault counted again");

        let mut s = compile_rxm_capped("head([])", tm::rxm::Caps { steps: 1, ..tm::rxm::DEFAULT_CAPS });
        assert_eq!(run_rxm_out(&mut s), 1, "the premise: the cap stopped compile's run before the fault");
        s.raise_rxm_cap(1_000_000).expect("rxm available");
        assert_eq!(run_rxm_out(&mut s), 1, "the fault, past the raised cap");
        assert_eq!((frame(&s), s.rxm_status().total_steps), ((2, 1, None, None), Some(2)));
    }

    /// Only a fault adds a step: a halt and every cap end on the last instruction completed, where `step_rxm`'s
    /// count, the last frame's step, `total_steps` and the cursor's own count agree.
    #[test]
    fn a_halt_or_a_cap_adds_no_rxm_step() {
        let steps = tm::rxm::Caps { steps: 3, ..tm::rxm::DEFAULT_CAPS };
        let cases = hard_cap_cases()
            .map(|(src, caps, _)| (src, caps))
            .into_iter()
            .chain([("let x = 40; x + 2", tm::rxm::DEFAULT_CAPS), (FACT3, steps)]);
        for (src, caps) in cases {
            let mut s = compile_rxm_capped(src, caps);
            let stepped = run_rxm_out(&mut s);
            let st = s.rxm_state(RXM_WHOLE).expect("rxm available");
            let cursor = &s.default_rxm_entry().expect("default rxm").leg.as_ref().expect("rxm available").cursor;
            assert_eq!((st.step, s.rxm_status().total_steps), (stepped, Some(stepped)), "{src} under {caps:?}");
            assert_eq!(cursor.steps_taken(), stepped, "the cursor's own count: {src} under {caps:?}");
        }
    }

    /// A fault no instruction raised is a step too: a fetch past the end of the program, which leaves the cursor
    /// on an index the listing does not have (`RxmCursor::pc`), counts as the leg's third step here.
    #[test]
    fn a_fetch_past_the_end_of_the_rxm_program_is_a_step_of_its_own() {
        use redextape_core::tm::rxm::{Instr, Reg};
        let code = vec![Instr::Li(Reg::Loc(0), 0), Instr::Li(Reg::Loc(1), 0)];
        let lowered = Lowered {
            origins: vec![0; code.len()],
            program: Program { code, labels: vec![] },
            synthetic: std::collections::BTreeSet::new(),
        };
        let mut leg = RxmLeg::run(SharedProgram(Rc::new(lowered)), tm::rxm::DEFAULT_CAPS);
        assert_eq!(leg.status().total_steps, Some(3), "two instructions and the fetch past them");
        let mut steps = 0;
        while leg.step() {
            steps += 1;
        }
        let past = Some(&trace::RxmStatus::Faulted("ran past end of program".to_string()));
        assert_eq!((leg.cursor.status(), leg.cursor.steps_taken()), (past, 2), "the premise: the cursor's fault");
        assert_eq!((steps, leg.status().total_steps), (3, Some(3)));
    }

    /// `|x| x + 1` types as a function, and the rxm leg lowers and runs it to a halt, so its value reads as
    /// `<fn>`, as `a_function_valued_program_reads_as_fn_on_the_lambda_and_tm_legs` has it for the other two.
    #[test]
    fn a_function_valued_program_reads_as_fn_on_the_rxm_leg() {
        let s = Session::compile("|x| x + 1", EncodingKind::Unary).session.expect("compiles");
        assert!(s.rxm_status().available, "the rxm lowering accepts this — against a decline this proves nothing");
        assert_eq!(s.rxm_value(), Ok(Decoded::Value { text: "<fn>".into() }));
    }

    /// A value `decode_rxm_ty_opaque` builds but `decoded_value` refuses to print: every suffix of a 5,000-element
    /// list shares its cells, so the decode is small in memory and about 25 million nodes printed, past
    /// `MAX_PRINT_NODES`. The TM run is capped at ten steps, since the TM would otherwise simulate this for
    /// its whole budget; the rxm run is not.
    #[test]
    fn rxm_value_reports_too_large_to_print_for_a_logically_enormous_decode() {
        let src = "fn upto(n) { if n == 0 { nil } else { cons(n, upto(n - 1)) } } \
                   fn tails(xs) { if is_empty(xs) { nil } else { cons(xs, tails(tail(xs))) } } tails(upto(5000))";
        let tm_caps = tm::TmCaps { steps: 10, ..tm::TM_DEFAULT_CAPS };
        let s = Session::compile_with_caps(
            Language::Redextape,
            Options::default(),
            src,
            EncodingKind::Unary,
            None,
            tm_caps,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("compiles");
        assert_eq!(s.rxm_status().run, Some(RunStatus::Running), "the leg is there");
        assert_eq!(s.rxm_value(), Ok(Decoded::TooLargeToPrint));
    }

    /// A value's types double with each `S` until expanding them costs more than a decode or a print may spend, or nest
    /// a list deeper with each until one nests past `MAX_TY_DEPTH`. So every leg that decodes answers `Undecodable`
    /// where the reference computes the value and only its print is refused.
    #[test]
    fn a_value_whose_types_cost_too_much_or_nest_too_deep_is_undecodable_on_every_decoded_leg() {
        for (field, layers, fits) in
            [("(T, T)", 10, true), ("(T, T)", 12, false), ("List<T>", 63, true), ("List<T>", 64, false)]
        {
            let src = format!(
                "enum P<T> {{ Z(List<T>), S(P<{field}>) }} {}P::Z([]){}",
                "P::S(".repeat(layers),
                ")".repeat(layers)
            );
            let mut s = Session::compile(&src, EncodingKind::Binary).session.expect("compiles");
            assert_eq!(s.run_lambda(1_000_000), Ok(RunStatus::Ended), "{field}, {layers}");
            let printed = Decoded::Value { text: format!("{}Z([]){}", "S(".repeat(layers), ")".repeat(layers)) };
            let (decoded, reference) =
                if fits { (printed.clone(), printed) } else { (Decoded::Undecodable, Decoded::TooLargeToPrint) };
            assert_eq!(s.lambda_value(), Ok(decoded.clone()), "λ, {field}, {layers}");
            assert_eq!(s.rxm_value(), Ok(decoded.clone()), "rxm, {field}, {layers}");
            assert_eq!(s.tm_value(), Ok(decoded), "TM, {field}, {layers}");
            assert_eq!(s.evaluate(), reference, "reference, {field}, {layers}");
        }
    }

    /// The frame at step 0 and at the end, through the session: nothing written, instruction 0 about to run
    /// and owned by the literal `40`; then `rr` holding 42 and nothing left to run.
    #[test]
    fn the_rxm_state_windows_the_cursor_and_names_its_owner() {
        let src = "let x = 40; x + 2";
        let mut s = Session::compile(src, EncodingKind::Unary).session.expect("compiles");
        let st = s.rxm_state(RXM_WHOLE).expect("rxm available");
        assert_eq!((st.step, st.pc, st.next, st.wrote), (0, 0, Some(0), None));
        let owner = st.source_node.and_then(|n| s.source_span(n)).map(|sp| &src[sp.start..sp.end]);
        assert_eq!(owner, Some("40"), "instruction 0's owner, through the session's own map");

        run_rxm_out(&mut s);
        let end = s.rxm_state(RXM_WHOLE).expect("rxm available");
        assert_eq!((end.step, end.rr.word.as_str(), end.next), (5, "42", None));
    }

    /// The link index carries one rxm owner per instruction the listing prints, and every instruction of a
    /// first-order program has one.
    #[test]
    fn the_link_index_carries_one_owner_per_listed_instruction() {
        let s = Session::compile(FACT3, EncodingKind::Unary).session.expect("compiles");
        let listing = s.rxm_program().expect("rxm available").listing;
        let owners = s.link_index(65_536).rxm_owner;
        assert_eq!(owners.len(), listing.len());
        assert!(owners.iter().all(|o| *o >= 0), "a first-order program owns every instruction: {owners:?}");
    }

    /// A higher-order program: `lower_rxm` refuses it and `defunc` rewrites it, so its rxm has labels
    /// `defunc` minted.
    const MAP: &str = "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } } \
                       map([3, 1, 2], |x| x + 1)";

    /// The rxm leg and the map index one lowering, on a program that lowers through `defunc`: the cursor's
    /// listing is the map's, line for line, and the link index's rxm column leaves unowned exactly the
    /// instructions `defunc` minted, at the same positions as the map.
    #[test]
    fn the_rxm_leg_and_the_map_index_one_lowering_through_defunc() {
        let s = Session::compile(MAP, EncodingKind::Unary).session.expect("compiles");
        let listing = s.rxm_program().expect("rxm available").listing;
        let tm_entry = s.default_tm_entry().expect("default tm");
        let rxm_entry = s.default_rxm_entry().expect("default rxm");
        assert_eq!((listing.len(), &listing), (54, &tm_entry.tm_map.tm_listing));
        let unowned: Vec<bool> = s.link_index(65_536).rxm_owner.iter().map(|o| *o < 0).collect();
        let minted: Vec<bool> = rxm_entry.rxm_map.rxm_owner.iter().map(Option::is_none).collect();
        assert_eq!((unowned.iter().filter(|u| **u).count(), &unowned), (17, &minted));
    }

    /// THE NUMBERS `tests/browser.rs` PINS, PINNED HERE TOO. That file asserts the values coming back
    /// across the wasm boundary are "the ones a native run produces", which is only a claim if a native
    /// run names the same ones. Both sides therefore hardcode this program's figures, and a change to
    /// either backend fails HERE first — natively, with a legible diff — rather than in a browser.
    #[test]
    fn the_reference_program_produces_the_figures_the_browser_test_pins() {
        let mut s = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary).session.expect("compiles");

        let p = s.tm_program().expect("TM available");
        assert_eq!(p.tapes, 5);
        assert_eq!(p.width, Some(64));
        assert_eq!(p.states.len(), 123);
        assert_eq!(p.start, 2);

        let mut delta = 0u64;
        while s.step_tm().expect("TM available") {
            delta += 1;
        }
        assert_eq!(delta, 2_870, "δ step count");
        assert_eq!(s.tm_state(3).expect("TM available").step, 2_870);

        let mut s = Session::compile("let x: Nat = 40; x + 2", EncodingKind::Unary).session.expect("compiles");
        let mut beta = 0u64;
        while s.step_lambda().expect("λ available") {
            beta += 1;
        }
        assert_eq!(beta, 7, "β step count");

        // Church 42: `λf. λx.` then `f` applied 42 times. `40 + 2` is the whole point of the fixture.
        let text = s.lambda_state(usize::MAX).expect("λ available").text;
        assert!(text.starts_with("λf. λx. f "), "the normal form is Church 42, got {text:?}");
        assert_eq!(text.matches("f (").count() + 1, 42, "Church 42 applies `f` 42 times, got {text:?}");
    }

    /// The reference interpreter is the ground truth the three-way oracle checks both backends against.
    /// Surfacing it means a disagreement is visible in the product, not only in CI.
    #[test]
    fn evaluate_answers_the_reference_value() {
        let c = Session::compile("let x = 40; x + 2", EncodingKind::Unary);
        let s = c.session.expect("compiles");
        assert_eq!(s.evaluate(), Decoded::Value { text: "42".to_string() });
    }

    /// A list renders through `format_value_capped`, which is what the product shows. `Value` itself cannot
    /// cross: `Value::Closure` holds an `Env` and an `Rc<Core>`.
    #[test]
    fn evaluate_renders_a_list_through_format_value_capped() {
        let c = Session::compile("[1, 2, 3]", EncodingKind::Unary);
        let s = c.session.expect("compiles");
        assert_eq!(s.evaluate(), Decoded::Value { text: "[1, 2, 3]".to_string() });
    }

    /// Every leg the results line reads prints a tuple by the program's type. A tuple is stored as the list of its
    /// parts, so a display site that dropped the type would show `[1, true]` on the reference and `[1, 1]` on a machine
    /// leg. The legs are compared together, so one failure names every leg that printed untyped.
    #[test]
    fn every_leg_prints_a_tuple_by_its_type() {
        for (src, text) in [
            ("(1, true)", "(1, true)"),
            ("let t = ((1, true), [2, 3]); (t.1, t.0)", "([2, 3], (1, true))"),
            ("('1', \"2 3\")", "('1', \"2 3\")"),
        ] {
            let mut s = Session::compile(src, EncodingKind::Unary).session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::Ended, "{src}");
            let want = Decoded::Value { text: text.to_string() };
            let seen = [
                ("reference", s.evaluate()),
                ("reference under a budget", s.evaluate_with_budget(1_000_000)),
                ("λ", s.lambda_value().expect("λ leg present")),
                ("TM", s.tm_value().expect("TM leg present")),
                ("rxm", s.rxm_value().expect("rxm leg present")),
            ];
            assert_eq!(seen, seen.clone().map(|(leg, _)| (leg, want.clone())), "{src}");
        }
    }

    /// **THE HAZARD THIS TEST PINS.** `evaluate`/`evaluateWithBudget` are `#[wasm_bindgen]`-reachable
    /// from an ordinary user-typed program, and a `tails`-shaped program builds a small-in-memory,
    /// logically enormous `Value` in O(m) interpreter steps (`Builtin::Tail` is an O(1) `Rc` clone)
    /// that an uncapped print would then walk forever. `decoded_of` routes every `Ok(v)` through
    /// `decoded_value`, which refuses past `MAX_PRINT_NODES` instead. Drives `decoded_of` directly
    /// with the fixture rather than running a program that builds one.
    #[test]
    fn evaluate_reports_too_large_to_print_for_a_logically_enormous_value() {
        assert_eq!(
            decoded_of(Ok(tiny_but_logically_enormous_dag()), &redextape_core::ty::Ty::Var(0), Language::Redextape),
            Decoded::TooLargeToPrint
        );
    }

    /// `lambda_value` sibling of the test above. `lambda_value` calls `decoded_or_undecodable` directly
    /// with `decode_lambda_ty_opaque`'s answer, so driving THAT function with `Some(fixture)` exercises the
    /// exact code path `lambdaValue()` runs, without a reduction that could build the shared term
    /// itself.
    #[test]
    fn lambda_value_reports_too_large_to_print_for_a_logically_enormous_decode() {
        assert_eq!(
            decoded_or_undecodable(
                Some(tiny_but_logically_enormous_dag()),
                &redextape_core::ty::Ty::Var(0),
                Language::Redextape
            ),
            Decoded::TooLargeToPrint
        );
    }

    /// `tm_value` sibling of the test above. `tm_value` calls the SAME `decoded_or_undecodable` with
    /// `decode_tape_ty_opaque`'s answer, the sharing-aware decode, so this is the sharpest
    /// of the three: a `tails`-shaped `.tm` program reaches this refusal at ~4,471 elements, far below
    /// any run cap.
    #[test]
    fn tm_value_reports_too_large_to_print_for_a_logically_enormous_decode() {
        assert_eq!(
            decoded_or_undecodable(
                Some(tiny_but_logically_enormous_dag()),
                &redextape_core::ty::Ty::Var(0),
                Language::Redextape
            ),
            Decoded::TooLargeToPrint
        );
    }

    /// `RunError::Runtime` must arrive as a message rather than as an abort.
    ///
    /// THE MESSAGE IS MATCHED ON A SUBSTRING, not merely checked non-empty. Every runtime fault carries
    /// a non-empty message — including "exceeded step budget" — so `!is_empty()` alone would stay green
    /// if `head([])` ever started faulting for some other reason entirely, proving only that SOMETHING
    /// went wrong. `head` is the word the intended fault names, and coupling to the full wording instead
    /// would make this a change-detector. Same convention as `every_session_error_says_what_went_wrong`.
    #[test]
    fn a_runtime_fault_is_reported_as_a_fault_not_an_abort() {
        let c = Session::compile("head([])", EncodingKind::Unary);
        let s = c.session.expect("the program is well-typed; it faults at runtime");
        match s.evaluate() {
            Decoded::Fault { message } => {
                assert!(message.contains("head"), "the fault must name what failed, got {message:?}");
            }
            other => panic!("expected a runtime fault, got {other:?}"),
        }
    }

    /// A BUDGET SMALLER THAN THE PROGRAM NEEDS FAULTS RATHER THAN RUNNING ON. The fixture is a runaway
    /// counter, which never terminates at all — so the only thing bounding `evaluate` on it is
    /// `DEFAULT_BUDGET`'s five million steps, spent inside one uninterruptible call.
    /// That is the freeze this method exists to let a caller bound.
    #[test]
    fn a_small_budget_faults_instead_of_running_long() {
        let s = Session::compile("let mut n = 1; while n > 0 { n = n + 1; } n", EncodingKind::Unary)
            .session
            .expect("a declined TM leg is still a session");
        match s.evaluate_with_budget(1_000) {
            Decoded::Fault { message } => {
                assert!(message.contains("budget"), "the fault must name what ran out, got {message:?}");
            }
            other => panic!("a nonterminating program under a 1,000-step budget must fault, got {other:?}"),
        }
    }

    /// A budget the program finishes inside changes NOTHING — same value, and same fault for a program
    /// that faults. That is what makes this a bound on the freeze rather than on the answer, and
    /// `head([])` is in the list so the agreement covers `Fault` and not only `Value`.
    #[test]
    fn a_generous_budget_answers_exactly_what_evaluate_answers() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "head([])"] {
            let s = Session::compile(src, EncodingKind::Unary).session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.evaluate_with_budget(1_000_000), s.evaluate(), "{src}: the budget changed the answer");
        }
    }

    /// `evaluate` reaches NEITHER middle state: `interp::eval` answers a `Value` or a `RuntimeError`,
    /// with no decoding step to fail and no partial run to report.
    #[test]
    fn evaluate_never_answers_unfinished_or_undecodable() {
        for src in ["let x = 40; x + 2", "[1, 2, 3]", "true", "head([])"] {
            let c = Session::compile(src, EncodingKind::Unary);
            let s = c.session.unwrap_or_else(|| panic!("{src} compiles"));
            assert!(
                !matches!(s.evaluate(), Decoded::Unfinished | Decoded::Undecodable),
                "{src}: evaluate reached a state it has no producer for"
            );
        }
    }

    /// `RunError::Static` is unreachable from a Session method, and this is what makes that structural
    /// rather than incidental: a session exists only for a program with no error-severity diagnostics.
    #[test]
    fn a_session_never_exists_for_a_program_with_static_errors() {
        assert!(Session::compile("let x = ;", EncodingKind::Unary).session.is_none());
        assert!(Session::compile("1 + true", EncodingKind::Unary).session.is_none());
    }

    /// **EVERY STATE THE RUN BILLS TO AN INSTRUCTION RESOLVES — ITS INSTRUCTION, AND FOR A FIRST-ORDER PROGRAM ITS
    /// OWNER.** State names depend on the field width, so this holds only because `char_entry` builds a leg's map at
    /// the width its run fitted or was pinned to.
    ///
    /// **THIS COUNTS RATHER THAN STEPPING UNTIL ONE STATE RESOLVES AN OWNER**, which a map built at
    /// `MIN_FIELD_WIDTH` passes with 47 of the sample's 121 billed states unresolved: the authority is
    /// `lower_tm_mapped` at the run's width, over a program lowered by `lower_rxm` and `defunc` rather than their
    /// `_mapped` twins the map uses, and every state must agree with it. Each fixture but the capped one runs wider
    /// than `MIN_FIELD_WIDTH`, or it could not tell the two widths apart.
    ///
    /// **EVERY ARM THAT YIELDS A LEG, AND THE DEFUNC ROAD.** A budget of 10 steps stops the sample in `HitCap` at the
    /// narrowest width (the fitting loop retries only an overflow); a pinned overflow is kept at 8. A program
    /// `lower_rxm` refuses reaches the TM half only through `defunc`, whose minted constructs own nothing: there
    /// every owned state is billed, and some billed states are not owned.
    #[test]
    fn every_billed_state_resolves_at_the_width_the_run_fitted() {
        let list20 = format!("[{}]", (1..=20).map(|n| n.to_string()).collect::<Vec<_>>().join(", "));
        let capped = tm::TmCaps { steps: 10, cells: tm::TM_DEFAULT_CAPS.cells };
        let higher = "fn apply2(f, x) { f(x) } fn add1(x) { x + 1 } apply2(add1, 5)";
        let overflows = "let x: Nat = 200; x + 100";
        for (src, kind, pin, caps, widens) in [
            ("let x: Nat = 40; x + 2", EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, true),
            ("let x: Nat = 40; x + 2", EncodingKind::Binary, None, tm::TM_DEFAULT_CAPS, true),
            (list20.as_str(), EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, true),
            ("let x: Nat = 40; x + 2", EncodingKind::Unary, None, capped, false),
            (higher, EncodingKind::Unary, None, tm::TM_DEFAULT_CAPS, true),
            // Pinned wider than auto's 8, on and off the widths auto tries, and a pinned run kept although it
            // overflows (300 needs nine bits).
            ("let x: Nat = 40; x + 2", EncodingKind::Binary, Some(16), tm::TM_DEFAULT_CAPS, true),
            ("let x: Nat = 40; x + 2", EncodingKind::Binary, Some(13), tm::TM_DEFAULT_CAPS, true),
            (overflows, EncodingKind::Binary, Some(8), tm::TM_DEFAULT_CAPS, true),
        ] {
            let s = Session::compile_with_caps(
                Language::Redextape,
                Options::default(),
                src,
                kind,
                pin,
                caps,
                tm::rxm::DEFAULT_CAPS,
            )
            .session
            .expect("compiles");
            let program = s.tm_program().expect("the TM leg runs this");
            let width = program.width.expect("a character machine has a width");
            if widens {
                assert!(width > tm::MIN_FIELD_WIDTH, "{src} {kind:?}: fits at the narrowest width");
            }
            if let Some(w) = pin {
                assert_eq!(width, w, "{src} {kind:?}: the pin is the width");
            }
            let tm_entry = s.default_tm_entry().expect("default tm");
            if src == overflows {
                assert!(matches!(char_leg(&s).run_end, RunEnd::Overflowed), "the premise: kept although it overflowed");
            }

            let (rxm, first_order) = match tm::lower_rxm(s.prepared.core()) {
                Ok(p) => (p, true),
                Err(tm::LowerError::Unsupported { .. }) => (
                    tm::lower_rxm(&tm::defunc(s.prepared.core()).expect("defunc")).expect("lowers after defunc"),
                    false,
                ),
                Err(e) => panic!("{src}: the fixture lowers: {e:?}"),
            };
            let (machine, origins) = tm::lower_tm_mapped(&rxm, &*kind.at(width)).expect("the fixture lays out");
            assert_eq!(machine.states.len(), program.states.len(), "{src} {kind:?}: the run's machine");
            let (mut billed, mut owned) = (0, 0);
            for (s_id, (state, origin)) in program.states.iter().zip(&origins).enumerate() {
                assert_eq!(state.instr, *origin, "{src} {kind:?}: state {s_id} ({})", state.name);
                let has_owner = tm_entry.tm_map.tm_owner(&state.name).is_some();
                assert!(
                    !has_owner || origin.is_some(),
                    "{src} {kind:?}: state {s_id} ({}) owned, unbilled",
                    state.name
                );
                if first_order {
                    assert_eq!(
                        has_owner,
                        origin.is_some(),
                        "{src} {kind:?}: state {s_id} ({}) billed, unowned",
                        state.name
                    );
                }
                billed += usize::from(origin.is_some());
                owned += usize::from(has_owner);
            }
            assert!(billed > 100, "{src} {kind:?}: {billed} billed states is too few to pin anything");
            if !first_order {
                assert!(owned > 0 && owned < billed, "{src} {kind:?}: {owned} of {billed} owned through defunc");
            }
            assert_eq!(program.listing, tm_entry.tm_map.tm_listing, "{src} {kind:?}");
            assert_eq!(program.listing.len(), rxm.code.len(), "{src} {kind:?}: one line per instruction");
            assert_eq!(program.labels, rxm.labels, "{src} {kind:?}");
        }
    }

    #[test]
    fn signed_int_sessions_agree_across_legs_and_surface_faults() {
        for (src, want) in
            [("3 - 5", "-2"), ("(-7 / 2, -7 % 2)", "(-3, -1)"), ("match -2 { -1 => 1, -2 => 2, _ => 3 }", "2")]
        {
            let mut s = Session::compile(src, EncodingKind::Unary).session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.run_lambda(1_000_000).expect("λ leg present"), RunStatus::Ended, "{src}");
            let expected = Decoded::Value { text: want.to_string() };
            assert_eq!(s.evaluate(), expected, "{src}: reference");
            assert_eq!(s.lambda_value(), Ok(expected.clone()), "{src}: λ");
            assert_eq!(s.tm_value(), Ok(expected.clone()), "{src}: unary TM");
            assert_eq!(s.rxm_value(), Ok(expected), "{src}: rxm");
        }

        let min_src = "-9223372036854775808";
        let s = Session::compile(min_src, EncodingKind::Binary).session.expect("i64::MIN compiles");
        let min_val = Decoded::Value { text: min_src.to_string() };
        assert_eq!(s.evaluate(), min_val);
        assert_eq!(s.rxm_value(), Ok(min_val.clone()));
        assert_eq!(s.tm_value(), Ok(min_val));

        for (src, fault) in [
            ("9223372036854775807 + 1", "integer overflow"),
            ("7 / 0", "division by zero"),
            ("7 % 0", "remainder by zero"),
            ("nat(-1)", "cannot convert a negative integer to a natural number"),
        ] {
            let s = Session::compile(src, EncodingKind::Binary).session.unwrap_or_else(|| panic!("{src} compiles"));
            assert_eq!(s.evaluate(), Decoded::Fault { message: fault.to_string() }, "{src}: reference");
            assert!(
                matches!(s.rxm_value(), Ok(Decoded::Fault { message }) if message.starts_with(fault) && message.contains(" at pc")),
                "{src}: rxm got {:?}",
                s.rxm_value()
            );
        }
    }

    const FACT: &str = include_str!("../../../web/src/examples/fact.rxt");

    /// **THE FRONT END RUNS ONCE, HOWEVER MANY FLAG SETS ARE OPEN**: a second run would build an equal `Core` with
    /// equal node ids, so only the count tells it from the first.
    #[test]
    fn one_core_serves_four_flag_sets_without_rebuilding_core() {
        let front_ends = FRONT_ENDS.with(std::cell::Cell::get);
        let c = Session::compile_core_with_caps(
            Language::Redextape,
            Options::default(),
            FACT,
            tm::TM_DEFAULT_CAPS,
            tm::rxm::DEFAULT_CAPS,
        );
        assert!(c.diagnostics.is_empty(), "{:?}", c.diagnostics);
        let mut s = c.session.expect("FACT compiles");
        assert_eq!(s.lowering_count(), 0);

        let lines = ["", "-O1", "-O2", "-O2 --no-opt dce"];
        let keys: Vec<String> = lines
            .iter()
            .map(|line| s.ensure_rxm_for(redextape_core::flags::View::Rxm, line).expect("valid flags"))
            .collect();
        let unique: std::collections::BTreeSet<&str> = keys.iter().map(String::as_str).collect();
        assert_eq!(unique.len(), 4, "four flag sets produce four distinct keys: {keys:?}");
        assert_eq!(s.lowering_count(), 4);
        for line in lines {
            s.ensure_tm(&format!("{line} --encoding binary")).expect("valid flags");
        }
        assert_eq!(s.tm_legs.len(), 4, "a TM leg for each flag set too");
        assert_eq!(s.lowering_count(), 4, "each on the lowering its rxm leg has");
        assert_eq!(FRONT_ENDS.with(std::cell::Cell::get) - front_ends, 1, "one front end for all eight legs");

        let o0_prog = s.rxm_program_for(&keys[0]).expect("O0 rxm program");
        let o2_prog = s.rxm_program_for(&keys[2]).expect("O2 rxm program");
        assert_ne!(o0_prog.listing, o2_prog.listing, "O2 must differ from O0 on FACT");

        for key in [&keys[0], &keys[2]] {
            let owners = s.rxm_owner_for(key);
            assert!(owners.iter().any(|&o| o >= 0), "{key}: expected owned instructions");
            for &owner in owners {
                if owner >= 0 {
                    let node = NodeId::try_from(owner).expect("non-negative i32 fits NodeId");
                    assert!(s.source_span(node).is_some(), "{key}: owner node {node} must resolve");
                }
            }
        }
    }

    #[test]
    fn dropping_one_consumer_keeps_shared_lowering_until_last_drops() {
        let mut s = Session::compile_core_with_caps(
            Language::Redextape,
            Options::default(),
            FACT,
            tm::TM_DEFAULT_CAPS,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("FACT compiles");

        let o2 = tm::OptConfig::for_level(tm::OptLevel::O2);
        let rxm_key = s.ensure_rxm_for(redextape_core::flags::View::Rxm, "-O2").expect("valid rxm flags");
        let tm_key = s.ensure_tm("-O2 --encoding binary").expect("valid tm flags");
        assert_eq!(s.lowering_count(), 1);
        assert!(s.prepared.lowered_for(o2).is_some(), "O2 lowering is cached in Prepared");

        s.drop_rxm(&rxm_key);
        assert_eq!(s.lowering_count(), 1, "TM still holds the O2 lowering");
        assert!(s.prepared.lowered_for(o2).is_some(), "TM still holds the O2 lowering in Prepared");
        assert_eq!(s.step_tm_for(&tm_key), Ok(true), "TM still steps after rxm drops");

        s.drop_tm(&tm_key);
        assert_eq!(s.lowering_count(), 0, "dropping last consumer evicts the O2 lowering");
        assert!(s.prepared.lowered_for(o2).is_none(), "dropping last consumer must evict O2 from Prepared");
    }

    #[test]
    fn tm_live_frames_owner_matches_live_locs_machine() {
        let mut s = Session::compile_core_with_caps(
            Language::Redextape,
            Options::default(),
            FACT,
            tm::TM_DEFAULT_CAPS,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("FACT compiles");

        let o2 = tm::OptConfig::for_level(tm::OptLevel::O2);
        assert_eq!(o2.frame_mode(), tm::FrameMode::LiveLocs);
        let key = s.ensure_tm("-O2 --encoding binary").expect("valid tm flags");
        let owners = s.tm_owner_for(&key);
        let prog = s.tm_program_for(&key).expect("O2 binary TM builds");
        assert_eq!(owners.len(), prog.states.len());
        assert!(owners.iter().any(|&o| o >= 0), "expected at least one owned TM state");

        let lowered = s.prepared.lowered_for(o2).expect("O2 cached").expect("O2 lowers");
        let enc = EncodingKind::Binary.at(prog.width.expect("a binary machine has a width"));
        let full_map = build_tm_map(lowered, &*enc, tm::FrameMode::FullBank);
        let full_owners = encode_tm_owners(&prog, &full_map.tm_name_to_node);
        assert_ne!(owners, full_owners.as_slice(), "FullBank map must disagree with LiveLocs machine owners");

        // The states each instruction billed, from the lowering itself: neither the names the leg's map is keyed by nor
        // the owners read through them.
        let (machine, billed) =
            tm::lower_tm_mapped_with(&lowered.program, &*enc, tm::FrameMode::LiveLocs).expect("the machine lays out");
        assert_eq!(machine.states.len(), prog.states.len());
        let mut owned = 0usize;
        let views = prog.states.iter().zip(owners);
        for ((state, instr), (shown, &owner)) in machine.states.iter().zip(&billed).zip(views) {
            assert_eq!(shown.name, state.name, "the leg's machine is the `LiveLocs` one");
            assert_eq!(shown.instr, *instr, "the instruction state {} bills", state.name);
            let origin = instr.map(|i| lowered.origins[i]).filter(|node| !lowered.synthetic.contains(node));
            let want = origin.map_or(-1, |node| i32::try_from(node).expect("FACT's ids fit an i32"));
            assert_eq!(owner, want, "the owner of state {}, which bills {instr:?}", state.name);
            if let Some(node) = origin {
                owned += 1;
                assert!(s.source_span(node).is_some(), "TM owner node {node} must resolve");
            }
        }
        assert!(owned > 0, "expected billed states with a source node on FACT");
    }

    #[test]
    fn ensure_rxm_for_accepts_clif_asm_llvm_flags_and_shares_opt_config() {
        let mut s = Session::compile_core_with_caps(
            Language::Redextape,
            Options::default(),
            FACT,
            tm::TM_DEFAULT_CAPS,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("FACT compiles");

        let clif_key =
            s.ensure_rxm_for(redextape_core::flags::View::Clif, "-O2 --cranelift-opt none").expect("clif flags");
        let asm_key = s.ensure_rxm_for(redextape_core::flags::View::Asm, "-O2 --target arm64").expect("asm flags");
        let llvm_key = s.ensure_rxm_for(redextape_core::flags::View::Llvm, "-O2").expect("llvm flags");
        assert_eq!(clif_key, asm_key);
        assert_eq!(clif_key, llvm_key);
        assert_eq!(s.lowering_count(), 1);
        assert!(s.clif_input_for(&clif_key).is_some());
        let refused =
            s.ensure_rxm_for(redextape_core::flags::View::Tm, "").expect_err("no rxm lowering backs a tm view");
        assert_eq!(refused.to_string(), "ensureRxmFor does not accept view \"tm\"");
    }

    /// The leg's cursor, before and after a rewind, and `clif_input_for` run the `Program` in `Prepared`'s cache, not a
    /// copy of it.
    #[test]
    fn an_rxm_leg_runs_the_program_its_cached_lowering_holds() {
        let mut s = Session::compile_core_with_caps(
            Language::Redextape,
            Options::default(),
            FACT,
            tm::TM_DEFAULT_CAPS,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("FACT compiles");
        let key = s.ensure_rxm_for(redextape_core::flags::View::Rxm, "-O2").expect("valid flags");
        let o2 = tm::OptConfig::for_level(tm::OptLevel::O2);
        let cached: &Program = &s.prepared.lowered_for(o2).expect("O2 cached").expect("O2 lowers").program;
        let run: &Program = s.clif_input_for(&key).expect("rxm available").program;
        assert!(std::ptr::eq(cached, run), "one program in memory, not two equal ones");

        // The cursor hands no program out, so its share of the cached one is counted.
        let holders = |s: &Session| Rc::strong_count(&rxm_leg(&s.rxm_legs, &key).expect("the leg ran").1.source.0);
        assert_eq!(holders(&s), 3, "the cache, the leg and its cursor");
        assert!(s.step_rxm_for(&key).expect("the leg steps"), "precondition: a step to rewind");
        s.rewind_rxm_for(&key).expect("the leg rewinds");
        assert_eq!(holders(&s), 3, "the cache, the leg and the cursor the rewind opened");
    }

    /// `None` is auto on the wire, so a pinned width it cannot carry has to be an error.
    #[test]
    fn a_pinned_width_too_wide_for_the_wire_is_refused_not_read_as_auto() {
        assert_eq!(wire_width(None), Ok(None));
        assert_eq!(wire_width(Some(FieldWidth::Auto)), Ok(None));
        for w in FIELD_WIDTHS {
            assert_eq!(wire_width(Some(FieldWidth::Pinned(w))), Ok(Some(u32::try_from(w).expect("a pinnable width"))));
        }
        let wide = usize::try_from(u64::from(u32::MAX) + 1).expect("the native tests run on 64 bits");
        let refused = FlagError::BadValue { flag: "--field-width", value: wide.to_string() };
        assert_eq!(wire_width(Some(FieldWidth::Pinned(wide))), Err(refused));
    }

    #[test]
    fn parse_view_flags_returns_canonical_keys_and_structured_errors() {
        use redextape_core::flags::{CraneliftOpt, MAX_LINE_BYTES, Target};
        use redextape_core::tm::{OptConfig, OptLevel};

        let o2 = OptConfig::for_level(OptLevel::O2);
        let o2_bits = o2.bits();
        let rxm_o2 = redextape_core::flags::rxm_key(o2);

        let check_ok = |view, line| match parse_view_flags(view, line) {
            ParsedViewFlags::Ok(ok) => ok,
            other => panic!("{view} {line:?} failed: {other:?}"),
        };
        let rxm = check_ok("rxm", "-O2");
        assert_eq!((rxm.key.as_str(), rxm.rxm_key.as_str(), rxm.opt_bits), (rxm_o2.as_str(), rxm_o2.as_str(), o2_bits));
        assert_eq!((rxm.encoding, rxm.field_width), (None, None));

        let tm = check_ok("tm", "-O2 --encoding binary --field-width 16");
        assert_eq!(tm.key, format!("tm:{o2_bits:x}:binary:16"));
        assert_eq!(tm.rxm_key, rxm_o2);
        assert_eq!((tm.encoding, tm.field_width), (Some("binary"), Some(16)));

        let tm_auto = check_ok("tm", "--encoding binary --field-width auto");
        assert_eq!(tm_auto.field_width, None);

        let clif = check_ok("clif", "-O2 --cranelift-opt none");
        assert_eq!(clif.key, format!("clif:{o2_bits:x}:{}", CraneliftOpt::None.name()));
        assert_eq!(clif.rxm_key, rxm_o2);
        assert_eq!(clif.cranelift, "none");

        let llvm = check_ok("llvm", "-O2");
        assert_eq!((llvm.key.as_str(), llvm.rxm_key.as_str()), (rxm_o2.as_str(), rxm_o2.as_str()));

        let asm = check_ok("asm", "-O2 --target arm64");
        assert_eq!(asm.key, format!("asm:{o2_bits:x}:{}:{}", CraneliftOpt::Speed.name(), Target::Arm64.name()));
        assert_eq!(asm.rxm_key, rxm_o2);
        assert_eq!(asm.target, "arm64");

        let check_err = |view, line| match parse_view_flags(view, line) {
            ParsedViewFlags::Err(err) => err.error,
            other => panic!("{view} {line:?} unexpectedly succeeded: {other:?}"),
        };
        assert!(matches!(check_err("rxm", "--bogus"), FlagErrorKind::Unknown { token } if token == "--bogus"));
        assert!(matches!(
            check_err("rxm", "--encoding binary"),
            FlagErrorKind::NotTaken { flag: "--encoding", view: "rxm" }
        ));
        assert!(matches!(check_err("tm", "--encoding"), FlagErrorKind::MissingValue { flag: "--encoding" }));
        assert!(matches!(
            check_err("tm", "--encoding ternary"),
            FlagErrorKind::BadValue { flag: "--encoding", value } if value == "ternary"
        ));
        assert!(matches!(
            check_err("tm", "--encoding unary --encoding binary"),
            FlagErrorKind::Repeated { flag: "--encoding" }
        ));
        assert!(matches!(
            check_err("rxm", "-O2 --optimize"),
            FlagErrorKind::Conflict { first: "-O", second: "--optimize" }
        ));
        let too_long = " ".repeat(MAX_LINE_BYTES + 1);
        assert!(matches!(check_err("rxm", &too_long), FlagErrorKind::TooLong));
        assert!(matches!(check_err("bogus", ""), FlagErrorKind::UnknownView { view } if view == "bogus"));
    }

    /// `1 + 2` with no leg yet.
    fn bare_session() -> Session {
        Session::compile_core_with_caps(
            Language::Redextape,
            Options::default(),
            "1 + 2",
            tm::TM_DEFAULT_CAPS,
            tm::rxm::DEFAULT_CAPS,
        )
        .session
        .expect("compiles")
    }

    /// The tm view's two doors, `parse_view_flags` and `ensure_tm`, agree on a line's key, which is the leg's.
    #[test]
    fn a_symbolic_line_is_taken_at_both_doors_and_so_is_one_that_names_no_encoding() {
        let o2 = OptConfig::for_level(tm::OptLevel::O2).bits();
        let named = Some("symbolic");
        for (line, encoding, key) in [
            ("--encoding symbolic", named, "tm:0:symbolic:auto".to_string()),
            ("--reg-tapes auto --encoding=symbolic", named, "tm:0:symbolic:auto".to_string()),
            ("-O2 --encoding symbolic", named, format!("tm:{o2:x}:symbolic:auto")),
            ("--encoding symbolic --reg-tapes 3", named, "tm:0:symbolic:3".to_string()),
            ("", None, "tm:0:symbolic:auto".to_string()),
            ("-O2 --reg-tapes 3", None, format!("tm:{o2:x}:symbolic:3")),
        ] {
            let ParsedViewFlags::Ok(parsed) = parse_view_flags("tm", line) else { panic!("{line:?} is refused") };
            assert_eq!((&parsed.key, parsed.encoding, parsed.field_width), (&key, encoding, None), "{line:?}");
            let mut s = bare_session();
            assert_eq!(s.ensure_tm(line), Ok(key.clone()), "{line:?}");
            assert_eq!(s.tm_legs.keys().collect::<Vec<_>>(), [&key], "{line:?}");
            assert!(s.tm_status_for(&key).available, "{line:?}");
        }
    }

    #[test]
    fn a_flag_the_encoding_does_not_take_names_the_encoding() {
        for (line, flag, encoding, words) in [
            (
                "--encoding binary --reg-tapes 3",
                "--reg-tapes",
                Some("binary"),
                "flag --reg-tapes is not accepted with encoding \"binary\"",
            ),
            (
                "--field-width 8 --encoding symbolic",
                "--field-width",
                Some("symbolic"),
                "flag --field-width is not accepted with encoding \"symbolic\"",
            ),
            (
                "--field-width 8",
                "--field-width",
                None,
                "flag --field-width is not accepted without an encoding that takes it",
            ),
        ] {
            let ParsedViewFlags::Err(parsed) = parse_view_flags("tm", line) else { panic!("{line:?} gave a key") };
            assert_eq!(parsed.error, FlagErrorKind::NotWithEncoding { flag, encoding }, "{line:?}");
            let mut s = bare_session();
            assert_eq!(s.ensure_tm(line).expect_err(line).to_string(), words, "{line:?}");
            assert!(s.tm_legs.is_empty(), "{line:?}: a refused line makes no leg");
        }
    }

    /// `compile` takes its encoding and width apart, so nothing before it has refused the pair.
    #[test]
    fn a_width_pinned_beside_symbolic_is_refused_by_compile() {
        let refused = |words: &str| Err(words.to_string());
        assert_eq!(compile_machine("symbolic", None), Ok((MachineKind::Symbolic, None)));
        for width in [0, 8] {
            let words = format!("width {width} is not accepted with encoding \"symbolic\"");
            assert_eq!(compile_machine("symbolic", Some(width)), refused(&words));
        }
        assert_eq!(compile_machine("unary", None), Ok((MachineKind::Unary, None)));
        assert_eq!(compile_machine("binary", Some(8)), Ok((MachineKind::Binary, Some(8))));
        assert_eq!(compile_machine("binary", Some(65)), refused("width 65 is not one of fieldWidths()"));
        assert_eq!(compile_machine("ternary", None), refused("unknown encoding \"ternary\""));
    }
}
